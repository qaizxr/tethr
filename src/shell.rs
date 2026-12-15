//! Windows-owned shell state: single-instance forwarding, tray icon & menu,
//! notifications, taskbar progress, Explorer context menu, and startup entry.
//! Only the GPUI UI thread touches the window handle and COM objects.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    cell::RefCell,
    ffi::{OsStr, OsString, c_void},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Component, Path, PathBuf, Prefix},
    ptr::null,
    sync::atomic::{AtomicPtr, Ordering},
    time::Duration,
};
use windows::Win32::{
    Foundation::HWND as Handle,
    System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
    UI::Shell::{ITaskbarList3, TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED, TaskbarList},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{
            DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW, Threading::CreateMutexW,
        },
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

#[derive(Default)]
struct CallbackState {
    alive: bool,
    notification_folder: Option<PathBuf>,
    incoming_paths: Vec<PathBuf>,
    tray_icon: Option<NOTIFYICONDATAW>,
    quit_requested: bool,
    taskbar_created: u32,
    taskbar_recreated: bool,
}

thread_local! {
    static STATE: RefCell<CallbackState> = RefCell::new(CallbackState::default());
}

/// Primary instance single-instance mutex handle held for process lifetime.
static INSTANCE_MUTEX: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

const CALLBACK: u32 = WM_APP + 473;
const COPYDATA_MAGIC: usize = 0x4B41_424C;
const MAX_COPYDATA_BYTES: u32 = 256 * 1024;
const MAX_FORWARDED_PATHS: usize = 4096;
const FORWARD_RETRY_ATTEMPTS: usize = 30;
const FORWARD_RETRY_DELAY: Duration = Duration::from_millis(50);
const SEND_TIMEOUT_MS: u32 = 2000;
const INSTANCE_MARKER: HANDLE = std::ptr::without_provenance_mut(0x5445_5448);
const MENU_OPEN: usize = 1;
const MENU_QUIT: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Integration {
    Startup,
    ExplorerContextMenu,
}

fn strip_verbatim(path: &Path) -> PathBuf {
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    const VERBATIM: [u16; 4] = [b'\\' as u16, b'\\' as u16, b'?' as u16, b'\\' as u16];
    if wide.starts_with(&VERBATIM) {
        let rest = &wide[4..];
        // Only strip `\\?\X:\...` drive-rooted verbatim paths; never strip `\\?\UNC\...`.
        if rest.len() >= 3
            && u8::try_from(rest[0]).is_ok_and(|c| c.is_ascii_alphabetic())
            && rest[1] == b':' as u16
            && (rest[2] == b'\\' as u16 || rest[2] == b'/' as u16)
        {
            return PathBuf::from(OsString::from_wide(rest));
        }
    }
    path.to_path_buf()
}

fn is_local_drive_path(path: &Path) -> bool {
    if path.as_os_str().is_empty() || path.as_os_str().encode_wide().any(|c| c == 0) {
        return false;
    }
    let mut comps = path.components();
    matches!(
        (comps.next(), comps.next()),
        (Some(Component::Prefix(p)), Some(Component::RootDir))
            if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    )
}

fn open_folder_impl(path: &Path) -> bool {
    let candidate = if path.is_absolute() {
        strip_verbatim(path)
    } else if let Ok(abs) = std::path::absolute(path) {
        strip_verbatim(&abs)
    } else {
        return false;
    };
    if !is_local_drive_path(&candidate) {
        return false;
    }
    let target = match std::fs::metadata(&candidate) {
        Ok(meta) if meta.is_dir() => candidate,
        Ok(meta) if meta.is_file() => match candidate.parent() {
            Some(parent) if is_local_drive_path(parent) && parent.is_dir() => parent.to_path_buf(),
            _ => return false,
        },
        _ => return false,
    };
    let mut wide: Vec<u16> = target.as_os_str().encode_wide().collect();
    if wide.contains(&0) {
        return false;
    }
    wide.push(0);
    // ShellExecuteW returns an HINSTANCE > 32 on success.
    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            w!("open"),
            wide.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    (res as usize) > 32
}

/// ShellExecuteW can block (busy shell/DDE) or, in the worst case, fault
/// on a pathological association — never let either take the GPUI UI
/// thread down with it. Run shell launches detached and swallow panics.
fn run_detached<F: FnOnce() + Send + 'static>(f: F) {
    std::thread::spawn(move || {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    });
}

pub fn open_folder(path: &Path) {
    let path = path.to_path_buf();
    run_detached(move || {
        open_folder_impl(&path);
    });
}

/// Windows Settings page for pairing Wi-Fi Direct devices
/// (Bluetooth & devices → Add device → Wireless display or dock).
pub const WIFI_DIRECT_SETTINGS_URI: &str = "ms-settings:bluetooth";

fn open_url_impl(url: &str) -> bool {
    if url.is_empty() || url.contains('\0') {
        return false;
    }
    let mut wide: Vec<u16> = url.encode_utf16().collect();
    wide.push(0);
    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            w!("open"),
            wide.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    (res as usize) > 32
}

pub fn open_url(url: &str) {
    let url = url.to_owned();
    run_detached(move || {
        open_url_impl(&url);
    });
}

unsafe fn restore_window(hwnd: HWND) {
    unsafe {
        if IsWindow(hwnd) == 0 {
            return;
        }
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        SetForegroundWindow(hwnd);
    }
}

fn prepare_forwarded_paths(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for path in paths.iter().take(MAX_FORWARDED_PATHS) {
        let candidate = if path.is_absolute() {
            strip_verbatim(path)
        } else if let Ok(abs) = std::path::absolute(path) {
            strip_verbatim(&abs)
        } else {
            continue;
        };
        if is_local_drive_path(&candidate) {
            out.push(candidate);
        }
    }
    out
}

unsafe fn find_tagged_window() -> Option<HWND> {
    unsafe {
        let mut cursor = std::ptr::null_mut();
        loop {
            let hwnd = FindWindowExW(std::ptr::null_mut(), cursor, null(), null());
            if hwnd.is_null() {
                return None;
            }
            cursor = hwnd;
            if GetPropW(hwnd, w!("Tethr.SingleInstance.Marker")) == INSTANCE_MARKER {
                return Some(hwnd);
            }
        }
    }
}

/// Acquire the per-user single-instance mutex. If another Tethr instance is
/// already running, forward any command-line paths to it and return `true`.
pub fn forward_to_existing(paths: &[PathBuf]) -> bool {
    if cfg!(test) {
        return false;
    }
    unsafe {
        let mutex = CreateMutexW(null(), 0, w!("Local\\Tethr.SingleInstance"));
        let err = GetLastError();
        let already_running = if mutex.is_null() {
            err == ERROR_ACCESS_DENIED || err == ERROR_ALREADY_EXISTS
        } else if err == ERROR_ALREADY_EXISTS {
            CloseHandle(mutex);
            true
        } else {
            if INSTANCE_MUTEX
                .compare_exchange(
                    std::ptr::null_mut(),
                    mutex,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_err()
            {
                CloseHandle(mutex);
            }
            false
        };
        if !already_running {
            return false;
        }

        let mut to_send = prepare_forwarded_paths(paths);
        let mut payload = serde_json::to_vec(&to_send).unwrap_or_default();
        while payload.len() > MAX_COPYDATA_BYTES as usize && !to_send.is_empty() {
            to_send.truncate(to_send.len() / 2);
            payload = serde_json::to_vec(&to_send).unwrap_or_default();
        }
        if payload.len() > MAX_COPYDATA_BYTES as usize {
            payload = b"[]".to_vec();
        }
        let cds = COPYDATASTRUCT {
            dwData: COPYDATA_MAGIC,
            cbData: payload.len() as u32,
            lpData: payload.as_ptr() as *mut _,
        };

        // Retry briefly so concurrent Explorer multi-select launches don't drop
        // paths while the primary instance is still creating and subclassing its window.
        for attempt in 0..FORWARD_RETRY_ATTEMPTS {
            if let Some(hwnd) = find_tagged_window() {
                let mut result: usize = 0;
                let ok = SendMessageTimeoutW(
                    hwnd,
                    WM_COPYDATA,
                    0,
                    (&cds as *const COPYDATASTRUCT) as isize,
                    SMTO_ABORTIFHUNG | SMTO_BLOCK,
                    SEND_TIMEOUT_MS,
                    &mut result,
                );
                if ok != 0 && result == 1 {
                    restore_window(hwnd);
                    break;
                }
            }
            if attempt + 1 < FORWARD_RETRY_ATTEMPTS {
                std::thread::sleep(FORWARD_RETRY_DELAY);
            }
        }
        true
    }
}

unsafe fn callback_inner(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM, id: usize) -> LRESULT {
    unsafe {
        let taskbar_msg = STATE.with(|s| s.borrow().taskbar_created);
        if taskbar_msg != 0 && msg == taskbar_msg {
            let icon = STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.taskbar_recreated = true;
                st.tray_icon
            });
            if let Some(icon) = icon {
                Shell_NotifyIconW(NIM_ADD, &icon);
            }
            return 0;
        }
        if msg == WM_COPYDATA {
            if l != 0 {
                let cds = std::ptr::read_unaligned(l as *const COPYDATASTRUCT);
                if cds.dwData == COPYDATA_MAGIC {
                    if cds.cbData > MAX_COPYDATA_BYTES {
                        return 0;
                    }
                    if !cds.lpData.is_null() && cds.cbData > 0 {
                        let bytes = std::slice::from_raw_parts(
                            cds.lpData.cast::<u8>(),
                            cds.cbData as usize,
                        );
                        if let Ok(paths) = serde_json::from_slice::<Vec<PathBuf>>(bytes) {
                            let valid: Vec<PathBuf> = paths
                                .into_iter()
                                .take(MAX_FORWARDED_PATHS)
                                .map(|p| strip_verbatim(&p))
                                .filter(|p| is_local_drive_path(p))
                                .collect();
                            if !valid.is_empty() {
                                STATE.with(|s| {
                                    let mut st = s.borrow_mut();
                                    let room =
                                        MAX_FORWARDED_PATHS.saturating_sub(st.incoming_paths.len());
                                    st.incoming_paths.extend(valid.into_iter().take(room));
                                });
                            }
                        }
                    }
                    restore_window(hwnd);
                    return 1;
                }
            }
            return DefSubclassProc(hwnd, msg, w, l);
        }
        if msg == CALLBACK {
            match l as u32 {
                NIN_BALLOONUSERCLICK => {
                    let folder = STATE.with(|s| s.borrow_mut().notification_folder.take());
                    if let Some(path) = folder
                        && open_folder_impl(&path)
                    {
                        return 0;
                    }
                    restore_window(hwnd);
                }
                WM_LBUTTONUP => {
                    restore_window(hwnd);
                }
                WM_RBUTTONUP => {
                    let menu = CreatePopupMenu();
                    if !menu.is_null() {
                        AppendMenuW(menu, MF_STRING, MENU_OPEN, w!("Open Tethr"));
                        AppendMenuW(menu, MF_SEPARATOR, 0, null());
                        AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("Quit Tethr"));
                        let mut pt = POINT::default();
                        GetCursorPos(&mut pt);
                        SetForegroundWindow(hwnd);
                        let cmd = TrackPopupMenu(
                            menu,
                            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                            pt.x,
                            pt.y,
                            0,
                            hwnd,
                            null(),
                        ) as usize;
                        DestroyMenu(menu);
                        if IsWindow(hwnd) == 0 {
                            return 0;
                        }
                        // Per Microsoft TrackPopupMenu docs: post WM_NULL so the taskbar
                        // registers a task switch and subsequent right-clicks behave cleanly.
                        PostMessageW(hwnd, WM_NULL, 0, 0);
                        let alive = STATE.with(|s| s.borrow().alive);
                        if !alive {
                            return 0;
                        }
                        if cmd == MENU_OPEN {
                            restore_window(hwnd);
                        } else if cmd == MENU_QUIT {
                            STATE.with(|s| s.borrow_mut().quit_requested = true);
                            PostMessageW(hwnd, WM_CLOSE, 0, 0);
                        }
                    }
                }
                _ => {}
            }
            return 0;
        }
        if msg == WM_NCDESTROY {
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.alive = false;
                st.tray_icon = None;
            });
            RemovePropW(hwnd, w!("Tethr.SingleInstance.Marker"));
            RemoveWindowSubclass(hwnd, Some(callback), id);
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

unsafe extern "system" fn callback(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _data: usize,
) -> LRESULT {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        callback_inner(hwnd, msg, w, l, id)
    }))
    .unwrap_or_else(|_| unsafe { DefSubclassProc(hwnd, msg, w, l) })
}

fn copy(dest: &mut [u16], text: &str) {
    dest.fill(0);
    let Some(max_units) = dest.len().checked_sub(1) else {
        return;
    };
    let mut pos = 0;
    let mut buf = [0u16; 2];
    for ch in text.chars() {
        let encoded = ch.encode_utf16(&mut buf);
        if pos + encoded.len() > max_units {
            break;
        }
        dest[pos..pos + encoded.len()].copy_from_slice(encoded);
        pos += encoded.len();
    }
}

fn create_taskbar_list() -> Option<ITaskbarList3> {
    unsafe {
        CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
            .ok()
            .filter(|obj| obj.HrInit().is_ok())
    }
}

pub struct Shell {
    hwnd: HWND,
    icon: NOTIFYICONDATAW,
    tray: bool,
    subclassed: bool,
    taskbar: RefCell<Option<ITaskbarList3>>,
}

impl Shell {
    pub fn new(window: &gpui::Window) -> Self {
        let hwnd = if cfg!(test) {
            std::ptr::null_mut()
        } else {
            match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
                Ok(RawWindowHandle::Win32(h)) => h.hwnd.get() as HWND,
                _ => std::ptr::null_mut(),
            }
        };
        let mut icon = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uCallbackMessage: CALLBACK,
            uFlags: NIF_MESSAGE | NIF_TIP | NIF_ICON,
            ..Default::default()
        };
        copy(&mut icon.szTip, "Tethr · Open transfers");
        let mut taskbar = None;
        let mut subclassed = false;
        if !hwnd.is_null() {
            unsafe {
                let msg = RegisterWindowMessageW(w!("TaskbarCreated"));
                STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    st.taskbar_created = msg;
                    st.taskbar_recreated = false;
                });
                subclassed = SetWindowSubclass(hwnd, Some(callback), 1, 0) != 0;
                if subclassed {
                    SetPropW(hwnd, w!("Tethr.SingleInstance.Marker"), INSTANCE_MARKER);
                    STATE.with(|s| s.borrow_mut().alive = true);
                }
                let module = GetModuleHandleW(null());
                let res_id = std::ptr::without_provenance(1);
                let big_icon = LoadImageW(
                    module,
                    res_id,
                    IMAGE_ICON,
                    GetSystemMetrics(SM_CXICON),
                    GetSystemMetrics(SM_CYICON),
                    LR_SHARED | LR_DEFAULTSIZE,
                ) as HICON;
                let small_icon = LoadImageW(
                    module,
                    res_id,
                    IMAGE_ICON,
                    GetSystemMetrics(SM_CXSMICON),
                    GetSystemMetrics(SM_CYSMICON),
                    LR_SHARED | LR_DEFAULTSIZE,
                ) as HICON;
                let effective_big = if !big_icon.is_null() {
                    big_icon
                } else {
                    small_icon
                };
                let effective_small = if !small_icon.is_null() {
                    small_icon
                } else {
                    big_icon
                };
                icon.hIcon = effective_small;
                if !effective_big.is_null() {
                    SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, effective_big as isize);
                }
                if !effective_small.is_null() {
                    SendMessageW(
                        hwnd,
                        WM_SETICON,
                        ICON_SMALL as usize,
                        effective_small as isize,
                    );
                }
                taskbar = create_taskbar_list();
            }
        }
        Self {
            hwnd,
            icon,
            tray: false,
            subclassed,
            taskbar: RefCell::new(taskbar),
        }
    }

    pub fn take_incoming_paths(&self) -> Vec<PathBuf> {
        STATE.with(|s| std::mem::take(&mut s.borrow_mut().incoming_paths))
    }

    pub fn take_quit_requested(&self) -> bool {
        STATE.with(|s| std::mem::replace(&mut s.borrow_mut().quit_requested, false))
    }

    fn register(&mut self) -> bool {
        if self.tray {
            return true;
        }
        if self.hwnd.is_null() || self.icon.hIcon.is_null() {
            return false;
        }
        self.icon.uFlags = NIF_MESSAGE | NIF_TIP | NIF_ICON;
        let icon = self.icon;
        unsafe {
            if !self.subclassed {
                self.subclassed = SetWindowSubclass(self.hwnd, Some(callback), 1, 0) != 0;
                if self.subclassed {
                    SetPropW(
                        self.hwnd,
                        w!("Tethr.SingleInstance.Marker"),
                        INSTANCE_MARKER,
                    );
                    STATE.with(|s| s.borrow_mut().alive = true);
                }
            }
            self.tray = self.subclassed && Shell_NotifyIconW(NIM_ADD, &icon) != 0;
        }
        if self.tray {
            STATE.with(|s| s.borrow_mut().tray_icon = Some(self.icon));
        }
        self.tray
    }

    pub fn hide(&mut self, w: &mut gpui::Window) {
        if self.register() {
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
        } else {
            w.minimize_window();
        }
    }

    pub fn notify(&mut self, message: &str) {
        self.balloon(message, None);
    }

    pub fn notify_folder(&mut self, path: PathBuf) {
        self.balloon(
            "Transfer complete. Click to open the destination folder.",
            Some(path),
        );
    }

    fn balloon(&mut self, message: &str, path: Option<PathBuf>) {
        if self.register() {
            STATE.with(|s| s.borrow_mut().notification_folder = path);
            let mut nid = self.icon;
            nid.uFlags = NIF_INFO;
            copy(&mut nid.szInfoTitle, "Tethr");
            copy(&mut nid.szInfo, message);
            nid.dwInfoFlags = NIIF_INFO;
            unsafe {
                Shell_NotifyIconW(NIM_MODIFY, &nid);
            }
        }
    }

    pub fn progress(&self, done: u64, total: u64, paused: bool) {
        if self.hwnd.is_null() {
            return;
        }
        let recreated =
            STATE.with(|s| std::mem::replace(&mut s.borrow_mut().taskbar_recreated, false));
        if recreated {
            *self.taskbar.borrow_mut() = create_taskbar_list();
        }
        let taskbar = self.taskbar.borrow().clone();
        if let Some(taskbar) = taskbar {
            unsafe {
                let hwnd = Handle(self.hwnd);
                let _ = taskbar.SetProgressState(
                    hwnd,
                    if total == 0 {
                        TBPF_NOPROGRESS
                    } else if paused {
                        TBPF_PAUSED
                    } else {
                        TBPF_NORMAL
                    },
                );
                if total > 0 {
                    let _ = taskbar.SetProgressValue(hwnd, done, total);
                }
            }
        }
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        let icon = self.icon;
        STATE.with(|s| *s.borrow_mut() = CallbackState::default());
        if self.tray {
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &icon);
            }
        }
        if !self.hwnd.is_null() && unsafe { IsWindow(self.hwnd) != 0 } {
            unsafe {
                RemovePropW(self.hwnd, w!("Tethr.SingleInstance.Marker"));
                if self.subclassed {
                    RemoveWindowSubclass(self.hwnd, Some(callback), 1);
                }
            }
        }
    }
}

fn quote_os(exe: &OsStr, suffix: &str) -> OsString {
    let mut out = OsString::with_capacity(exe.len() + suffix.len() + 2);
    out.push("\"");
    out.push(exe);
    out.push("\"");
    out.push(suffix);
    out
}

/// Read whether Windows currently launches Tethr at sign-in.
pub fn is_startup_enabled() -> bool {
    if cfg!(test) {
        return false;
    }
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let has_run_entry = user
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .and_then(|run| run.get_value::<OsString, _>("Tethr"))
        .is_ok();
    if !has_run_entry {
        return false;
    }
    // Task Manager disables Run entries by setting bit 0 of the first byte
    // in Explorer\StartupApproved\Run (e.g. 0x03).
    if let Ok(approved) =
        user.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run")
        && let Ok(val) = approved.get_raw_value("Tethr")
        && val.bytes.first().is_some_and(|&b| (b & 1) != 0)
    {
        return false;
    }
    true
}

/// One-time cleanup of the pre-Tethr ("Kable") startup entry.
pub fn remove_legacy_startup() {
    if cfg!(test) {
        return;
    }
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE},
    };
    let user = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(run) = user.open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Run",
        KEY_QUERY_VALUE | KEY_SET_VALUE,
    ) && run.get_value::<OsString, _>("Kable").is_ok()
    {
        let _ = run.delete_value("Kable");
    }
}

pub fn integrate(kind: Integration, on: bool) -> anyhow::Result<()> {
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE},
    };
    let exe = strip_verbatim(&std::env::current_exe()?).into_os_string();
    let user = RegKey::predef(HKEY_CURRENT_USER);
    match kind {
        Integration::Startup => {
            let (run, _) = user.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?;
            if on {
                run.set_value("Tethr", &quote_os(&exe, ""))?;
                if let Ok(approved) = user.open_subkey_with_flags(
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
                    KEY_QUERY_VALUE | KEY_SET_VALUE,
                ) && approved.get_raw_value("Tethr").is_ok()
                {
                    let _ = approved.delete_value("Tethr");
                }
            } else if run.get_value::<OsString, _>("Tethr").is_ok() {
                run.delete_value("Tethr")?;
            }
            if run.get_value::<OsString, _>("Kable").is_ok() {
                run.delete_value("Kable")?;
            }
        }
        Integration::ExplorerContextMenu => {
            for ext in ["*", "Directory"] {
                let key = format!(r"Software\Classes\{ext}\shell\Tethr.Send");
                if on {
                    let (verb, _) = user.create_subkey(&key)?;
                    verb.set_value("", &"Send with Tethr")?;
                    verb.set_value("Icon", &quote_os(&exe, ",0"))?;
                    let (cmd, _) = verb.create_subkey("command")?;
                    cmd.set_value("", &quote_os(&exe, " \"%1\""))?;
                } else if user.open_subkey(&key).is_ok() {
                    user.delete_subkey_all(&key)?;
                }
                let legacy_key = format!(r"Software\Classes\{ext}\shell\Kable.Send");
                if user.open_subkey(&legacy_key).is_ok() {
                    user.delete_subkey_all(&legacy_key)?;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn open_folder_rejects_paths_it_must_not_launch() {
        // None of these may reach ShellExecuteW (or panic).
        assert!(!open_folder_impl(Path::new("")));
        assert!(!open_folder_impl(Path::new(
            r"C:\this\path\does\not\exist\tethr-test"
        )));
        assert!(!open_folder_impl(Path::new(
            r"\\?\C:\this\path\does\not\exist"
        )));
        assert!(!open_folder_impl(Path::new(r"\\server\share\folder")));
        assert!(!open_folder_impl(Path::new(r"\\?\UNC\server\share")));
        assert!(!open_folder_impl(&PathBuf::from("relative-missing-dir")));
    }

    #[test]
    fn open_url_rejects_empty_and_nul() {
        assert!(!open_url_impl(""));
        assert!(!open_url_impl("ms-settings:bluetooth\0junk"));
    }
}
