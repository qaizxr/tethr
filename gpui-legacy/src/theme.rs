//! Single source of truth for Tethr's flat tonal dark and light palettes.
use gpui::{Hsla, black, canvas, prelude::*, px, quad, transparent_black, white};

pub(crate) const FIELD_HEIGHT: f32 = 32.;
pub(crate) const FIELD_INSET: f32 = 12.;

/// App-controlled colour scheme (the Desktop pref wins over the OS).
pub struct AppLight(pub bool);
impl gpui::Global for AppLight {}

pub fn is_light(cx: &gpui::App) -> bool {
    cx.try_global::<AppLight>().is_some_and(|l| l.0)
}

pub fn current(cx: &gpui::App) -> Palette {
    palette(is_light(cx))
}

/// Complete flat tonal palette for either light or dark mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub light: bool,
    pub deep: u32,
    pub bg: u32,
    pub panel: u32,
    pub raised: u32,
    pub layer_hi: u32,
    pub hover: u32,
    pub active: u32,
    pub field: u32,
    pub field_hover: u32,
    pub text: u32,
    pub text_muted: u32,
    pub text_faint: u32,
    pub icon: u32,
    pub accent: u32,
    pub focus: u32,
    pub info: u32,
    pub danger: u32,
    pub success: u32,
    pub warning: u32,
    pub contrast: u32,
    pub contrast_hover: u32,
    pub contrast_active: u32,
    pub on_contrast: u32,
    pub switch_off: u32,
}

impl Palette {
    pub fn tint(&self, alpha: f32) -> Hsla {
        if self.light {
            black().opacity(alpha)
        } else {
            white().opacity(alpha)
        }
    }

    pub fn hover_fill(&self) -> Hsla {
        self.tint(if self.light { 0.05 } else { 0.06 })
    }

    pub fn pressed_fill(&self) -> Hsla {
        self.tint(if self.light { 0.08 } else { 0.10 })
    }

    pub fn selection(&self) -> Hsla {
        gpui::Hsla::from(gpui::rgb(self.accent)).opacity(0.30)
    }

    /// Segmented-control track. Dark enough to contrast with both the page
    /// background and raised cards it can sit on (the Appearance switcher
    /// look: black track, lighter selected pill).
    pub fn seg_track(&self) -> u32 {
        if self.light { self.raised } else { self.deep }
    }

    /// Selected segment pill, contrasting with [`Self::seg_track`].
    pub fn seg_active(&self) -> u32 {
        if self.light { self.bg } else { self.raised }
    }

    /// Card fill: a lighter grey than the page, like the active sidebar
    /// pill — cards separate by tone alone, with no border or drop shadow.
    /// Dark: `raised`, one step above `panel`. Light: `panel`, one step
    /// below the white page background.
    pub fn card(&self) -> u32 {
        if self.light { self.panel } else { self.raised }
    }

    // No edge/groove/shadow helpers: surfaces separate by tonal fill
    // alone — no borders, no drop shadows, no inset bevels.
}

pub const fn palette(light: bool) -> Palette {
    if light {
        Palette {
            light: true,
            deep: 0xf4f4f5,
            bg: 0xffffff,
            panel: 0xf4f4f5,
            raised: 0xeaeaec,
            layer_hi: 0xe4e4e7,
            hover: 0xdcdce0,
            active: 0xd0d0d6,
            field: 0xffffff,
            field_hover: 0xf0f0f2,
            text: 0x161616,
            text_muted: 0x5c5c5c,
            text_faint: 0x767676,
            icon: 0x3a3a3a,
            accent: 0x65a30d,
            focus: 0x4d7c0f,
            info: 0x2563eb,
            danger: 0xb82d35,
            success: 0x198b43,
            warning: 0xb7791f,
            contrast: 0x242424,
            contrast_hover: 0x383838,
            contrast_active: 0x161616,
            on_contrast: 0xfafafa,
            switch_off: 0xc8c8cc,
        }
    } else {
        Palette {
            light: false,
            deep: 0x050505,
            bg: 0x161616,
            panel: 0x222222,
            raised: 0x2c2c2c,
            layer_hi: 0x343434,
            hover: 0x3a3a3a,
            active: 0x2e2e2e,
            field: 0x1c1c1c,
            field_hover: 0x262626,
            text: 0xfafafa,
            text_muted: 0xaeaeae,
            text_faint: 0x808080,
            icon: 0xdbdbdb,
            accent: 0xa3e635,
            focus: 0xbef264,
            info: 0x4589ff,
            danger: 0xf17471,
            success: 0x6bd586,
            warning: 0xf2cf76,
            contrast: 0x6e6e6e,
            contrast_hover: 0x565656,
            contrast_active: 0x444444,
            on_contrast: 0xffffff,
            switch_off: 0x5c5c5c,
        }
    }
}

/// Keyboard focus ring matching a control's corner radius.
pub fn focus_ring_radius(color: Hsla, radius: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let gap = px(2.);
            let edge = quad(
                bounds.dilate(gap + px(2.)),
                px(radius + 2.),
                transparent_black(),
                px(2.),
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
