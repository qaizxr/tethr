//! Tethr's Rune kit: the OpenCode theme exactly as shipped — its tokens,
//! elevation shadows and hairline borders, type scale, radii, glyphs and
//! springs. No overrides; the default Rune look throughout.
use rune_kit::Kit;

pub fn kit(dark: bool) -> &'static Kit {
    rune_theme_opencode::kit(dark)
}
