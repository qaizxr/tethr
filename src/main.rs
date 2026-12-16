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
    gpui_kit::application()
        // `Assets` is only Kit's default component bundle (a subset of
        // Lucide); Tethr icons such as Wifi, Plug, Gauge and Clock are not
        // in it and rendered blank. `AllAssets` embeds the full catalog.
        .with_assets(gpui_kit::assets::AllAssets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            tethr::init(cx);
            let prefs = Prefs::load();
            let mut max_w = 2200.0_f32;
            let mut max_h = 1600.0_f32;
            if let Some(display) = cx.primary_display() {
                let work = display.visible_bounds();
                let work_w: f32 = work.size.width.into();
                let work_h: f32 = work.size.height.into();
                if work_w >= 740. {
                    max_w = max_w.min(work_w);
                }
                if work_h >= 540. {
                    max_h = max_h.min(work_h);
                }
            }
            let width = if prefs.width.is_finite() {
                prefs.width.clamp(740., max_w)
            } else {
                1000.0_f32.min(max_w)
            };
            let height = if prefs.height.is_finite() {
                prefs.height.clamp(540., max_h)
            } else {
                680.0_f32.min(max_h)
            };
            let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
            gpui_kit::open_window(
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
                cx,
                move |w: &mut gpui::Window, cx: &mut gpui::App| {
                    w.set_window_title("Tethr");
                    cx.new(move |cx| Desktop::new(prefs, cli_paths, w, cx))
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
