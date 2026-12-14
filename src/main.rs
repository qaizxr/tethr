mod app;
#[cfg(test)]
mod app_tests;
mod art;
mod direct;
mod kit;
mod link;
mod prefs;
mod review;
mod scenes;
mod shell;
mod transfers;
mod views;

use app::{Action, Desktop, Page};
use prefs::Prefs;
use rune::{App, AppSpec, CloseResponse, Key, KeyEvent, Tx};
use std::path::PathBuf;
use std::time::Duration;

fn default_desktop() -> Desktop {
    Desktop::new(Prefs::default(), Vec::new())
}

fn on_key_capture(s: &mut Desktop, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let modal = s.link.has_modal()
        || s.confirm_discard
        || s.open_menu == Some(crate::prefs::MenuId::ClearHistory);
    if let Key::Command(c) = ev.key {
        if (ev.mods.cmd || ev.mods.ctrl) && !modal {
            match c {
                'b' => {
                    s.act(Action::ToggleSidebar, tx);
                    return true;
                }
                'f' => {
                    let key = match s.page {
                        Page::History if !s.prefs.history.is_empty() => Some("history-search"),
                        Page::Settings => Some("settings-search"),
                        _ => None,
                    };
                    if let Some(key) = key {
                        tx.focus(key, true);
                        return true;
                    }
                }
                ',' => {
                    s.act(Action::Page(Page::Settings), tx);
                    return true;
                }
                '1' => {
                    s.act(Action::Page(s.home()), tx);
                    return true;
                }
                '2' | 't' => {
                    s.act(Action::Page(Page::Transfers), tx);
                    return true;
                }
                '3' => {
                    s.act(Action::Page(Page::Speed), tx);
                    return true;
                }
                '4' | 'h' => {
                    s.act(Action::Page(Page::History), tx);
                    return true;
                }
                _ => {}
            }
        }
        return false;
    }
    if ev.key == Key::Escape {
        if modal {
            return false;
        }
        if s.open_menu.is_some() {
            s.open_menu = None;
            return true;
        }
        if s.page == Page::History && !s.history_search.text.is_empty() {
            s.act(Action::ClearSearch, tx);
            return true;
        }
        if s.connection_help.is_some() || !s.message.is_empty() {
            s.act(Action::Dismiss, tx);
            return true;
        }
        if s.page == Page::Home && s.direct.is_open() {
            s.act(Action::CancelDirect, tx);
            return true;
        }
        if s.page == Page::Devices && s.network_details {
            s.act(Action::ToggleNetwork, tx);
            return true;
        }
        if s.page == Page::Settings && !s.search.text.is_empty() {
            s.search.replace_text("");
            return true;
        }
        s.act(Action::Back, tx);
        return true;
    }
    false
}

fn on_close_request(s: &mut Desktop, _tx: &mut Tx) -> CloseResponse {
    let quitting = s.quit_requested;
    if !quitting && (s.transfers.has_active() || s.prefs.background) {
        s.shell.hide();
        CloseResponse::Defer
    } else {
        CloseResponse::Close
    }
}

fn on_close(s: &mut Desktop, _tx: &mut Tx) {
    if s.edits.take().is_some() {
        s.apply_field_edits();
    }
    let size = s.last_size;
    s.persist_window_and_prefs(size);
}

fn main() {
    // NOTE: Rune/winit must create its event loop on the main thread, so no
    // big-stack wrapper thread here. The stack size is raised via the
    // linker flag in `.cargo/config.toml` (`/STACK:67108864`), which the
    // debug renderer needs on Windows.
    real_main();
}

fn real_main() {
    // Render fixtures without opening user files or registering Windows integrations.
    let snapshot = std::env::args_os().any(|arg| arg == "--snap");
    if !snapshot && !rune::single_instance("dev.hammerscale.tethr") {
        return;
    }
    if !snapshot {
        shell::register_notifications();
        let _ = rune::set_app_icon(include_bytes!("../assets/tethr.png").to_vec());
        rune::set_app_id("dev.hammerscale.tethr");
        shell::remove_legacy_startup();
    }
    let prefs = if snapshot {
        Prefs::default()
    } else {
        Prefs::load()
    };
    let size = (
        prefs.width.clamp(740.0, 2200.0),
        prefs.height.clamp(540.0, 1600.0),
    );
    let spec = AppSpec {
        min_size: Some((740.0, 540.0)),
        fonts: rune_theme_opencode::FONTS,
        families: rune_theme_opencode::FAMILIES,
        scenes: scenes::SCENES,
        ..AppSpec::new(
            "Tethr",
            size,
            default_desktop,
            if snapshot {
                views::snapshot
            } else {
                views::view
            },
        )
    };
    let app = App::new(spec)
        .titlebar(rune::Titlebar::new(40.0))
        .color_scheme(prefs.appearance.color_scheme())
        .on_key_capture(on_key_capture)
        .on_close_request(on_close_request)
        .on_close(on_close)
        .on_open_files(|s: &mut Desktop, paths, _| s.add_paths(paths.to_vec()));
    if snapshot {
        app.run();
        return;
    }
    let cli_paths: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .collect();
    let handle = app.handle();
    let ready_handle = handle.clone();
    let mut notify_handle = Some(handle.clone());
    app.init(move || {
        let mut d = Desktop::new(prefs, cli_paths);
        d.app_handle = Some(handle.clone());
        d.shell.set_app_handle(handle);
        d
    })
    .on_ready(move |window| {
        let window = window.clone();
        let handle = ready_handle.clone();
        handle.update(move |s, _| {
            s.shell.set_window(window);
        });
        shell::init_notifications(notify_handle.take().unwrap());
        let poll_handle = handle.clone();
        std::thread::spawn(move || {
            let cadence_ms = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(83));
            loop {
                std::thread::sleep(Duration::from_millis(
                    cadence_ms.load(std::sync::atomic::Ordering::Relaxed),
                ));
                let cadence_ref = cadence_ms.clone();
                poll_handle.update_if(move |s, tx| {
                    let mut dirty = s.poll();
                    dirty |= s.copy_addr.poll(tx.clock());
                    if s.edits
                        .is_some_and(|t| t.elapsed() >= Duration::from_millis(600))
                    {
                        s.edits = None;
                        if s.apply_field_edits() {
                            s.restart_server_in_place();
                        }
                        dirty = true;
                    }
                    cadence_ref.store(
                        s.poll_cadence().as_millis() as u64,
                        std::sync::atomic::Ordering::Relaxed,
                    );
                    dirty
                });
            }
        });
        // Sync launch-at-sign-in from the OS (Rune login item), and create
        // a thread that keeps state polled while the window is hidden too.
        let status_handle = handle.clone();
        std::thread::spawn(move || {
            let status = rune::login_item_status();
            if status.is_supported() {
                let enabled = status.is_enabled();
                status_handle.update(move |s, _| s.prefs.startup = enabled);
            }
        });
    })
    .run();
}
