//! OpenCode v2 dark design tokens for Tethr (dark-only: no light palette).
//!
//! Matches the exact surface hierarchy, semantic state colors, and
//! typography previously supplied by `rune-theme-opencode`.
use gpui::{Hsla, canvas, prelude::*, px, quad, rgba, transparent_black};

pub const FIELD_HEIGHT: f32 = 30.;
pub const FIELD_INSET: f32 = 10.;
pub const MONO_FONT: &str = "Consolas";

pub fn current(_cx: &gpui::App) -> Palette {
    palette()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StateColors {
    pub bg: Hsla,
    pub fg: Hsla,
    pub border: Hsla,
}

/// Complete OpenCode v2 dark palette.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub bg_deep: Hsla,
    pub bg_base: Hsla,
    pub layer_01: Hsla,
    pub layer_02: Hsla,
    pub layer_03: Hsla,
    pub layer_04: Hsla,
    pub bg_contrast: Hsla,
    pub bg_button_neutral: Hsla,
    pub bg_accent: Hsla,
    pub text_base: Hsla,
    pub text_muted: Hsla,
    pub text_faint: Hsla,
    pub text_contrast: Hsla,
    pub icon_base: Hsla,
    pub icon_muted: Hsla,
    pub icon_faint: Hsla,
    pub icon_contrast: Hsla,
    pub icon_accent: Hsla,
    pub border_muted: Hsla,
    pub border_base: Hsla,
    pub border_strong: Hsla,
    pub border_focus: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
    pub contrast_hover: Hsla,
    pub contrast_pressed: Hsla,
    pub scrim: Hsla,
    pub knob: Hsla,
    pub knob_on: Hsla,
    pub success: StateColors,
    pub warning: StateColors,
    pub danger: StateColors,
    pub info: StateColors,
    /// Dedicated per-connection-mode accents (homepage tiles). Deliberately
    /// decoupled from the semantic state colors above so an unavailable
    /// mode never renders in a "success"/"warning" tint.
    pub mode_wifi: StateColors,
    pub mode_usb: StateColors,
    pub mode_ethernet: StateColors,
    pub mode_direct: StateColors,
}

fn hex(v: u32) -> Hsla {
    rgba(v).into()
}

pub fn palette() -> Palette {
    Palette {
        bg_deep: hex(0x080808ff),
        bg_base: hex(0x161616ff),
        layer_01: hex(0x242424ff),
        layer_02: hex(0x2e2e2eff),
        layer_03: hex(0x3a3a3aff),
        layer_04: hex(0x5c5c5cff),
        bg_contrast: hex(0x5c5c5cff),
        bg_button_neutral: hex(0xffffff0f),
        bg_accent: hex(0x3b5cf6ff),
        text_base: hex(0xfafafaff),
        text_muted: hex(0xaeaeaeff),
        text_faint: hex(0x959595ff),
        text_contrast: hex(0xffffffff),
        icon_base: hex(0xdbdbdbff),
        icon_muted: hex(0x808080ff),
        icon_faint: hex(0x5c5c5cff),
        icon_contrast: hex(0xfafafaff),
        icon_accent: hex(0xa2bcffff),
        border_muted: hex(0xffffff14),
        border_base: hex(0xffffff1a),
        border_strong: hex(0xffffff33),
        border_focus: hex(0xa2bcffff),
        hover: hex(0xffffff0f),
        pressed: hex(0xffffff1a),
        contrast_hover: hex(0x4c4c4cff),
        contrast_pressed: hex(0x3d3d3dff),
        scrim: hex(0x00000099),
        knob: hex(0xf2f2f2ff),
        knob_on: hex(0xeeeeeeff),
        success: StateColors {
            bg: hex(0x14361dff),
            fg: hex(0x6bd586ff),
            border: hex(0x1d783cff),
        },
        warning: StateColors {
            bg: hex(0x4b4025ff),
            fg: hex(0xf2cf76ff),
            border: hex(0xac8833ff),
        },
        danger: StateColors {
            bg: hex(0x461516ff),
            fg: hex(0xf17471ff),
            border: hex(0x97252bff),
        },
        info: StateColors {
            bg: hex(0x021945ff),
            fg: hex(0x7698fdff),
            border: hex(0x2c47c8ff),
        },
        mode_wifi: StateColors {
            bg: hex(0x12284dff),
            fg: hex(0x7dabffff),
            border: hex(0x2b55a8ff),
        },
        mode_usb: StateColors {
            bg: hex(0x33240aff),
            fg: hex(0xf2cf76ff),
            border: hex(0xac8833ff),
        },
        mode_ethernet: StateColors {
            bg: hex(0x0f2e1dff),
            fg: hex(0x4ade80ff),
            border: hex(0x15803dff),
        },
        mode_direct: StateColors {
            bg: hex(0x2a1454ff),
            fg: hex(0xc4b5fdff),
            border: hex(0x4c1d95ff),
        },
    }
}

impl Palette {
    pub fn selection(&self) -> Hsla {
        self.border_focus.opacity(0.30)
    }
}

/// Keyboard focus ring matching a control's corner radius.
pub fn focus_ring_radius(color: Hsla, radius: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let gap = px(1.5);
            let stroke = px(1.5);
            let edge = quad(
                bounds.dilate(gap + stroke),
                px(radius + 3.),
                transparent_black(),
                stroke,
                color,
                Default::default(),
            );
            window.paint_quad(edge);
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
