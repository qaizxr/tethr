//! Windows-owned shell state. Only the GPUI thread touches the window and COM.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    ptr::null,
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
            DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW,
            Threading::CreateMutexW,
        },
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

#[derive(Default)]
struct CallbackState {
    notification_folder: Option<PathBuf>,
    incoming_paths: Vec<PathBuf>,
    tray_icon: Option<NOTIFYICONDATAW>,
    quit_requested: bool,
    taskbar_created: u32,
}

thread_local! {
    static STATE: RefCell<CallbackState> = RefCell::new(CallbackState::default());
}

const CALLBACK: u32 = WM_APP + 473;
const COPYDATA_MAGIC: usize = 0x4B41_424C;
const MENU_OPEN: usize = 1;
const MENU_QUIT: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Integration {
    Startup,
    ExplorerContextMenu,
}

pub fn open_folder(path: &Path) {
    let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
}

unsafe fn restore_window(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        SetForegroundWindow(hwnd);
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
        if mutex.is_null() || GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        CloseHandle(mutex);
        let payload = serde_json::to_vec(paths).unwrap_or_default();
        let cds = COPYDATASTRUCT {
            dwData: COPYDATA_MAGIC,
            cbData: payload.len() as u32,
            lpData: payload.as_ptr() as *mut _,
        };
        // Walk all top-level windows titled "Tethr" (avoiding unrelated Explorer
        // windows that happen to have a folder named "Tethr") until one accepts
        // our COPYDATA_MAGIC handshake.
        let mut cursor = std::ptr::null_mut();
        loop {
            let hwnd = FindWindowExW(std::ptr::null_mut(), cursor, null(), w!("Tethr"));
            if hwnd.is_null() {
                break;
            }
            cursor = hwnd;
            let mut class_buf = [0u16; 64];
            let len = GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32);
            if len > 0 {
                let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
                if class_name == "CabinetWClass" || class_name == "ExploreWClass" {
                    continue;
                }
            }
            if SendMessageW(hwnd, WM_COPYDATA, 0, (&cds as *const COPYDATASTRUCT) as isize) == 1 {
                restore_window(hwnd);
                break;
            }
        }
        true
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
    unsafe {
        let taskbar_msg = STATE.with(|s| s.borrow().taskbar_created);
        if taskbar_msg != 0 && msg == taskbar_msg {
            STATE.with(|s| {
                if let Some(icon) = s.borrow().tray_icon.as_ref() {
                    Shell_NotifyIconW(NIM_ADD, icon);
                }
            });
            return 0;
        }
        if msg == WM_COPYDATA {
            let cds = (l as *const COPYDATASTRUCT).as_ref();
            if let Some(cds) = cds
                && cds.dwData == COPYDATA_MAGIC
            {
                if !cds.lpData.is_null() && cds.cbData > 0 {
                    let bytes =
                        std::slice::from_raw_parts(cds.lpData.cast::<u8>(), cds.cbData as usize);
                    if let Ok(paths) = serde_json::from_slice::<Vec<PathBuf>>(bytes) {
                        STATE.with(|s| s.borrow_mut().incoming_paths.extend(paths));
                    }
                }
                restore_window(hwnd);
                return 1;
            }
            return DefSubclassProc(hwnd, msg, w, l);
        }
        if msg == CALLBACK {
            match l as u32 {
                NIN_BALLOONUSERCLICK => {
                    let folder = STATE.with(|s| s.borrow_mut().notification_folder.take());
                    if let Some(path) = folder
                        && std::process::Command::new("explorer.exe")
                            .arg(path)
                            .spawn()
                            .is_ok()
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
            RemoveWindowSubclass(hwnd, Some(callback), id);
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

fn copy(dest: &mut [u16], text: &str) {
    dest.fill(0);
    let len = dest.len() - 1;
    for (slot, c) in dest.iter_mut().take(len).zip(text.encode_utf16()) {
        *slot = c
    }
}

pub struct Shell {
    hwnd: HWND,
    icon: NOTIFYICONDATAW,
    tray: bool,
    subclassed: bool,
    taskbar: Option<ITaskbarList3>,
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
            ..Default::default()
        };
        copy(&mut icon.szTip, "Tethr · Open transfers");
        let mut taskbar = None;
        let mut subclassed = false;
        if !hwnd.is_null() {
            unsafe {
                let msg = RegisterWindowMessageW(w!("TaskbarCreated"));
                STATE.with(|s| s.borrow_mut().taskbar_created = msg);
                subclassed = SetWindowSubclass(hwnd, Some(callback), 1, 0) != 0;
                icon.hIcon = LoadIconW(GetModuleHandleW(null()), std::ptr::without_provenance(1));
                SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, icon.hIcon as isize);
                SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon.hIcon as isize);
                taskbar =
                    CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
                        .ok()
                        .filter(|obj| obj.HrInit().is_ok());
            }
        }
        Self {
            hwnd,
            icon,
            tray: false,
            subclassed,
            taskbar,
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
        unsafe {
            if !self.subclassed {
                self.subclassed = SetWindowSubclass(self.hwnd, Some(callback), 1, 0) != 0;
            }
            self.tray = self.subclassed && Shell_NotifyIconW(NIM_ADD, &self.icon) != 0;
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
            w.minimize_window()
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
            self.icon.uFlags = NIF_INFO;
            copy(&mut self.icon.szInfoTitle, "Tethr");
            copy(&mut self.icon.szInfo, message);
            self.icon.dwInfoFlags = NIIF_INFO;
            unsafe {
                Shell_NotifyIconW(NIM_MODIFY, &self.icon);
            }
        }
    }

    pub fn progress(&self, done: u64, total: u64, paused: bool) {
        if let Some(taskbar) = &self.taskbar {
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
        STATE.with(|s| *s.borrow_mut() = CallbackState::default());
        if self.tray {
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &self.icon);
            }
        }
        if self.subclassed && !self.hwnd.is_null() {
            unsafe {
                RemoveWindowSubclass(self.hwnd, Some(callback), 1);
            }
        }
    }
}

pub fn integrate(kind: Integration, on: bool) -> anyhow::Result<()> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let exe = std::env::current_exe()?;
    let user = RegKey::predef(HKEY_CURRENT_USER);
    match kind {
        Integration::Startup => {
            let (run, _) = user.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?;
            if on {
                run.set_value("Tethr", &format!("\"{}\"", exe.display()))?
            } else if run.get_value::<String, _>("Tethr").is_ok() {
                run.delete_value("Tethr")?
            }
            // Remove the pre-Tethr startup entry so it cannot launch the old binary.
            if run.get_value::<String, _>("Kable").is_ok() {
                run.delete_value("Kable")?;
            }
        }
        Integration::ExplorerContextMenu => {
            for ext in ["*", "Directory"] {
                let key = format!(r"Software\Classes\{ext}\shell\Tethr.Send");
                if on {
                    let (verb, _) = user.create_subkey(&key)?;
                    verb.set_value("", &"Send with Tethr")?;
                    verb.set_value("Icon", &exe.as_os_str())?;
                    let (cmd, _) = verb.create_subkey("command")?;
                    cmd.set_value("", &format!("\"{}\" \"%1\"", exe.display()))?;
                } else if user.open_subkey(&key).is_ok() {
                    user.delete_subkey_all(&key)?
                }
                // Remove the pre-Tethr Explorer verb so both Send actions
                // do not appear side by side.
                let legacy_key = format!(r"Software\Classes\{ext}\shell\Kable.Send");
                if user.open_subkey(&legacy_key).is_ok() {
                    user.delete_subkey_all(&legacy_key)?;
                }
            }
        }
    }
    Ok(())
}
