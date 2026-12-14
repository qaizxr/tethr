#![cfg_attr(windows, windows_subsystem = "windows")]
mod app;
#[cfg(test)]
mod app_tests;
mod art;
mod direct;
mod link;
mod prefs;
mod review;
mod scroll;
mod shell;
mod transfers;
mod views;

use app::Desktop;
use gpui::{
    App, Bounds, QuitMode, TaskExt, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px,
    size,
};
use prefs::Prefs;
use std::path::PathBuf;

fn main() {
    let cli_paths: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .filter(|_| !cfg!(test))
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .collect();
    if shell::forward_to_existing(&cli_paths) {
        return;
    }
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            tethr::init(cx);
            let prefs = Prefs::load();
            let bounds = Bounds::centered(
                None,
                size(
                    px(prefs.width.clamp(740., 2200.)),
                    px(prefs.height.clamp(540., 1600.)),
                ),
                cx,
            );
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(740.), px(540.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Tethr".into()),
                        appears_transparent: true,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |w, cx| {
                    w.set_window_title("Tethr");
                    cx.new(move |cx| Desktop::new(prefs, cli_paths, w, cx))
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        })
}
