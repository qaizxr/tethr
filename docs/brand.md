# Tethr brand guidelines

The [original logo board](../assets/brand/reference.svg) defines the artwork, colors and proportions. Write **Tethr** in prose and interface labels. The lowercase lettering in the logo is custom vector artwork.

## App icon

![Primary Tethr icon](../assets/brand/icon-primary.svg)

Use the [primary icon](../assets/brand/icon-primary.svg) for Windows, the tray, notifications and the app’s connection illustration. The [reversed](../assets/brand/icon-reversed.svg) and [white](../assets/brand/icon-light.svg) tiles are alternate treatments.

On a 512 × 512 canvas, the tile has a corner radius of 114. The symbol is a bold rounded tether-arrow rising from lower left to upper right. The diagonal shaft is 56 units wide and runs from (146, 366) to (358, 154). The arrowhead runs from (204, 154) to (358, 154) to (358, 308), with rounded caps and joins. Keep the opening clear at small sizes. The board shows 96, 64, 40 and 28 px examples.

## Logo and wordmark

| Background | Symbol | Lettering | Artwork |
| --- | --- | --- | --- |
| White or light | Ink | Ink | [Light background SVG](../assets/brand/lockup-light.svg) |
| Ink or dark | Lime | Paper | [Dark background SVG](../assets/brand/lockup-dark.svg) |

Scale each horizontal logo as one unit. Both exports have a transparent 4:1 canvas and preserve the board’s symbol spacing and letterforms. Use the matching version in Settings → About. In the title bar, use the app name in Inter (GPUI Kit’s interface font).

## Palette

| Color | Hex | RGB | Use |
| --- | --- | --- | --- |
| Lime | `#B8F23A` | 184, 242, 58 | Primary tile and symbol on dark surfaces |
| Ink | `#0D0D0B` | 13, 13, 11 | Primary symbol, light background lettering and reversed tile |
| Paper | `#F6F6F1` | 246, 246, 241 | Lettering on dark backgrounds |

The board uses white for the light logo example and alternate tile. GPUI Kit’s Default Dark theme supplies the interface colors, typography and control states; the lime and ink above are brand-only (app icon, lockups).

## Regenerating Windows assets

The SVG files in [assets/brand](../assets/brand) are the editable masters. The mark is a single ink or lime arrow, so it works over any surface. After editing the vectors, run `./assets/build-icon.ps1` from the project root. It runs the [Rust exporter](../examples/build_brand.rs) to generate the PNG logos, the 256 px shell icon and the 11 Windows icon sizes from 16 through 256 px. Rebuild the application to embed them.
