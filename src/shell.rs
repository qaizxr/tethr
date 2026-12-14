//! Windows shell integration on Rune's defaults: tray icon, toast
//! notifications, taskbar progress, login item, and the Explorer
//! "Send with Tethr" verb (the one piece with no framework default).
use rune::{Taskbar, TaskbarProgress, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, WindowHandle};
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Integration {
    Startup,
    ExplorerContextMenu,
}

pub fn open_folder(path: &Path) {
    let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
}

/// The embedded PNG icon decoded to RGBA, for the tray.
pub fn tray_icon() -> Option<TrayIcon> {
    let (w, h, rgba) = crate::art::decode_png_rgba(include_bytes!("../assets/tethr.png"))?;
    Some(TrayIcon::rgba(w, h, rgba))
}

fn app_handle_slot() -> &'static Mutex<Option<rune::AppHandle<crate::app::Desktop>>> {
    static SLOT: OnceLock<Mutex<Option<rune::AppHandle<crate::app::Desktop>>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

/// Write the embedded icon to a temp PNG (toast identity wants a file) and
/// register this process's notification identity. Call before `App::run`.
pub fn register_notifications() {
    let icon_path = std::env::temp_dir().join("tethr-icon.png");
    let _ = std::fs::write(&icon_path, include_bytes!("../assets/tethr.png"));
    let _ = rune_notify::register(
        &rune_notify::Identity::new("dev.hammerscale.tethr", "Tethr").icon(icon_path),
    );
}

/// Remember the app handle so toast clicks can raise the window, and route
/// notification clicks: open the folder when the toast carried one.
pub fn init_notifications(handle: rune::AppHandle<crate::app::Desktop>) {
    *app_handle_slot().lock().unwrap() = Some(handle);
    rune_notify::on_click(|click| {
        if let Some(folder) = click.get("folder") {
            open_folder(Path::new(folder));
        }
        if let Some(handle) = app_handle_slot().lock().unwrap().clone() {
            handle.show();
        }
    });
}

pub struct Shell {
    pub tray: Option<Tray>,
    pub window: Option<WindowHandle>,
    app_handle: Option<rune::AppHandle<crate::app::Desktop>>,
    notify_seq: u64,
}

impl Default for Shell {
    fn default() -> Self {
        Self { tray: None, window: None, app_handle: None, notify_seq: 0 }
    }
}

impl Shell {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_app_handle(&mut self, handle: rune::AppHandle<crate::app::Desktop>) {
        self.app_handle = Some(handle);
    }

    pub fn set_window(&mut self, window: WindowHandle) {
        self.window = Some(window);
    }

    /// Create the tray icon (idempotent): click raises the window, the menu
    /// offers Open / Quit.
    pub fn install_tray(&mut self) {
        if self.tray.is_some() {
            return;
        }
        let Some(handle) = self.app_handle.clone() else { return };
        let Some(icon) = tray_icon() else { return };
        let click_handle = handle.clone();
        let menu_handle = handle.clone();
        let spec = TraySpec::new("dev.hammerscale.tethr", "Tethr", icon)
            .tooltip("Tethr · Open transfers")
            .menu(vec![
                TrayItem::Action {
                    id: "open".into(),
                    label: "Open Tethr".into(),
                    enabled: true,
                },
                TrayItem::Separator,
                TrayItem::Action {
                    id: "quit".into(),
                    label: "Quit Tethr".into(),
                    enabled: true,
                },
            ]);
        self.tray = Tray::new(spec, move |event| match event {
            TrayEvent::Activate { .. } => {
                let h = click_handle.clone();
                h.update(|s, _| s.shell.show_window());
            }
            TrayEvent::Menu(id) if id == "open" => {
                let h = menu_handle.clone();
                h.update(|s, _| s.shell.show_window());
            }
            TrayEvent::Menu(id) if id == "quit" => {
                let h = menu_handle.clone();
                h.update(|s, _| {
                    s.quit_requested = true;
                    if let Some(w) = s.shell.window.clone() {
                        w.close();
                    }
                });
            }
            _ => {}
        })
        .ok();
    }

    pub fn show_window(&mut self) {
        if let Some(w) = &self.window {
            w.show();
            w.activate("tethr-tray");
        } else if let Some(h) = &self.app_handle {
            h.show();
        }
    }

    pub fn hide(&mut self) {
        self.install_tray();
        if let Some(w) = &self.window {
            w.hide();
        } else if let Some(h) = &self.app_handle {
            h.hide();
        }
    }

    pub fn notify(&mut self, message: &str) {
        self.post(message, None);
    }

    pub fn notify_folder(&mut self, path: PathBuf) {
        self.post(
            "Transfer complete. Click to open the destination folder.",
            Some(path.display().to_string()),
        );
    }

    fn post(&mut self, message: &str, folder: Option<String>) {
        self.notify_seq += 1;
        let mut note = rune_notify::Notification::new(
            format!("tethr-{}", self.notify_seq),
            "Tethr",
        )
        .body(message.to_owned());
        if let Some(folder) = folder {
            note = note.info("folder", folder);
        }
        rune_notify::post(&note);
    }

    pub fn progress(&self, done: u64, total: u64, paused: bool) {
        let Some(window) = &self.window else { return };
        let state = if total == 0 {
            TaskbarProgress::None
        } else if paused {
            TaskbarProgress::Paused
        } else {
            let _ = done;
            TaskbarProgress::Busy
        };
        window.set_taskbar(Taskbar::new().progress(state));
    }
}

/// Registry integration with no Rune default: the Explorer "Send with
/// Tethr" verb. Launch-at-sign-in is Rune's `set_login_item` instead.
pub fn integrate_explorer(on: bool) -> anyhow::Result<()> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let exe = std::env::current_exe()?;
    let user = RegKey::predef(HKEY_CURRENT_USER);
    for ext in ["*", "Directory"] {
        let key = format!(r"Software\Classes\{ext}\shell\Tethr.Send");
        if on {
            let (verb, _) = user.create_subkey(&key)?;
            verb.set_value("", &"Send with Tethr")?;
            verb.set_value("Icon", &exe.as_os_str())?;
            let (cmd, _) = verb.create_subkey("command")?;
            cmd.set_value("", &format!("\"{}\" \"%1\"", exe.display()))?;
        } else if user.open_subkey(&key).is_ok() {
            user.delete_subkey_all(&key)?;
        }
        // Remove the pre-Tethr Explorer verb so both Send actions do not appear side by side.
        let legacy_key = format!(r"Software\Classes\{ext}\shell\Kable.Send");
        if user.open_subkey(&legacy_key).is_ok() {
            user.delete_subkey_all(&legacy_key)?;
        }
    }
    Ok(())
}

/// One-time cleanup of the pre-Tethr ("Kable") startup entry.
pub fn remove_legacy_startup() {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let user = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(run) = user.open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Run",
        winreg::enums::KEY_SET_VALUE,
    ) && run.get_value::<String, _>("Kable").is_ok()
    {
        let _ = run.delete_value("Kable");
    }
}
