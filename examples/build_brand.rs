//! Render the supplied brand vectors at each size Windows uses.
use anyhow::{Context, Result};
use resvg::{tiny_skia, usvg};
use std::{fs, path::Path};

fn render(svg: &Path, width: u32) -> Result<Vec<u8>> {
    render_bytes(&fs::read(svg)?, width)
}

fn render_bytes(svg: &[u8], width: u32) -> Result<Vec<u8>> {
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default())?;
    let scale = width as f32 / tree.size().width();
    let height = (tree.size().height() * scale).round() as u32;
    let mut pixels = tiny_skia::Pixmap::new(width, height).context("invalid logo dimensions")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixels.as_mut(),
    );
    Ok(pixels.encode_png()?)
}

/// Optically enlarged variant for the small shell sizes (taskbar, tray,
/// title bar): at 16–48px the master's 56-unit stroke thins to ~2px, so the
/// symbol is scaled up slightly and given a 64-unit stroke to stay crisp.
/// Mirrors the small variant in `src/art.rs`.
const ICON_SMALL_SVG: &[u8] =
    br##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">
  <rect width="512" height="512" rx="114" fill="#B8F23A"/>
  <path d="M128 384L368 144M192 144H368V320" fill="none" stroke="#0D0D0B" stroke-width="64" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

fn main() -> Result<()> {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let brand = assets.join("brand");
    for variant in ["lockup-light", "lockup-dark"] {
        let path = brand.join(variant);
        fs::write(
            path.with_extension("png"),
            render(&path.with_extension("svg"), 560)?,
        )?;
    }
    let source = brand.join("icon-primary.svg");
    fs::write(assets.join("tethr.png"), render(&source, 256)?)?;

    // ICO stores a six-byte header, a directory of 16-byte entries and PNG data.
    let sizes = [16, 20, 24, 28, 32, 40, 48, 64, 96, 128, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut data = Vec::new();
    let directory_end = 6 + 16 * sizes.len();
    for size in sizes {
        let png = if size <= 48 {
            render_bytes(ICON_SMALL_SVG, size)?
        } else {
            render(&source, size)?
        };
        let side = size as u8; // 256 is encoded as zero.
        ico.extend([side, side, 0, 0, 1, 0, 32, 0]);
        ico.extend((png.len() as u32).to_le_bytes());
        ico.extend(((directory_end + data.len()) as u32).to_le_bytes());
        data.extend(png);
    }
    ico.extend(data);
    fs::write(assets.join("tethr.ico"), ico)?;
    Ok(())
}
