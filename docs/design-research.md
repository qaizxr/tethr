# Anthropic Interface Design Research — Transferable Principles for Tethr

Date of research: 2026-12-13. Scope: how Anthropic designs its product interfaces
(anthropic.com, claude.com / claude.ai, Claude Console/docs), and which principles a
professional designer can legitimately extract for a Windows GPUI desktop utility —
Tethr — constrained to: dark/light themes, lime accent, flat tonal surfaces with **no
borders and no drop shadows**, Inter body font, simple geometric app icon, app name
(not logo) in the title bar, cards in a lighter grey tonal fill like the active sidebar
item. Those constraints are the app owner's decisions and are not relitigated here.

## How to read this document — evidence tags

Every claim is tagged so nothing invented is presented as Anthropic doctrine:

- **[Documented]** — Anthropic states it in its own published docs/help/product material.
- **[Observed]** — read directly from Anthropic's own shipped CSS/HTML/assets on
  2026-12-13. Observed values are *descriptive of the current build*, not published rules,
  and will drift as the sites are rebuilt (Next.js chunk hashes rotate).
- **[Corroboration]** — official Apple HIG / Material Design 3 / Microsoft Fluent guidance
  that supports or bounds the same principle.
- **[Inference]** — my professional reading of the above. Labelled as such; treat as
  recommendation, not fact.

Primary sources only. Third-party brand roundups, studio case studies, and SEO token
transcriptions encountered during search were **excluded** and are not cited anywhere below.

---

## 1. Sources checked

### Anthropic — documented (their own words/docs)

| Source | What it is | Evidence type |
|---|---|---|
| [Design guidelines — MCP Apps in Claude](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines) | Anthropic's published host style variables (colour, type, radius, border, shadow tokens for light+dark) plus prose guidance ("generous padding", icon style, WCAG AA, 44pt targets). The closest thing to a published Anthropic token spec — but scoped to *apps embedded inside Claude*, not necessarily identical to claude.ai/Console internals. | Documented |
| [Blend your MCP App with Claude's theme](https://claude.com/docs/connectors/building/mcp-apps/transparent-theming) | Transparent/borderless hosting, host tokens adapting to light/dark, `prefersBorder: false`. | Documented |
| [Customizing your appearance settings](https://support.claude.com/en/articles/8887527-customizing-your-appearance-settings) | Claude's own Settings: Theme = System/Light/Dark; Interface font = Default / Anthropic Sans / System / OpenDyslexic / Atkinson Hyperlegible Next; Response font = Match interface or Anthropic Serif. | Documented |
| [Link your Claude organization button](https://platform.claude.com/docs/en/manage-claude/oauth-apps/linked-billing/link-button) | A fully specified Anthropic button: 40px height, 8px radius, 1px border, 14px/500 text, sentence case ("text-transform: none"), focus = 2px outline at 2px offset + 2px ring, logo fill `#D97757` (Clay spark only). | Documented |
| [`anthropics/skills` brand-guidelines SKILL.md](https://github.com/anthropics/skills/blob/main/skills/brand-guidelines/SKILL.md) | Anthropic-org GitHub skill listing brand colours: Dark `#141413`, Light `#faf9f5`, Mid Gray `#b0aea5`, Light Gray `#e8e6dc`; accents Orange `#d97757`, Blue `#6a9bcc`, Green `#788c5d`. **Caveat:** its typography section (Poppins headings / Lora body) contradicts the shipped products — see §6. Colours corroborate the observed tokens; typography in this file is *not* relied on. | Documented, partially contradicted |
| [anthropic.com/press-kit](https://www.anthropic.com/press-kit) | Redirects to a ZIP. Contents listed 2026-12-13: Anthropic/Claude logos in Slate/Ivory/One-color SVG+PNG, Claude Icon (Rounded/Square), Claude Spark in Clay only, headshots, executive bios PDF. **No written brand rules inside.** | Documented (artifact) |
| [brand.anthropic.com/typography](https://brand.anthropic.com/typography) | Linked from Anthropic's MCP guidelines as the font download source. It is a JS single-page app (`noindex`) whose text could not be extracted; no font licence/specimen text was retrieved. | Documented link; content not retrieved |

### Anthropic — observed from their own shipped front-ends

| Source | Notes |
|---|---|
| [anthropic.com](https://www.anthropic.com/) + linked stylesheets, e.g. `/_next/static/chunks/3t4x6jrp765wb.css`, `3uub8dwhq11yr.css` (retrieved 2026-12-13) | CSS custom properties: warm grey ramp, ivory/slate themes, type classes, spacing, radii, button heights, motion durations/easings, 20px `currentColor` icons. |
| [claude.com](https://claude.com/) + linked stylesheets (retrieved 2026-12-13) | `--color-clay:#d97757`, `--color-clay-hover:#c6613f`, `--color-clay-dark:#c46849`, grey ramp identical to anthropic.com, `--text-width-body:60ch`, soft shadow tokens, easing tokens. |
| claude.ai | Returned HTTP 403 to automated fetch; the signed-in app was **not** inspected. Claims about claude.ai rest on the docs/help pages above, not screenshots. |
| Claude Console (platform.claude.com app) | Login-walled; no public token/design spec for the Console UI itself was found. The OAuth button spec above is the only Console-adjacent published component spec located. |

### Corroborating official guidance (Apple / Google / Microsoft only)

- Apple HIG: [Typography](https://developer.apple.com/design/human-interface-guidelines/typography),
  [Color](https://developer.apple.com/design/human-interface-guidelines/color),
  [Dark Mode](https://developer.apple.com/design/human-interface-guidelines/dark-mode),
  [Layout](https://developer.apple.com/design/human-interface-guidelines/layout)
  (read via Apple's `.md` versions of the same official pages).
- Material Design 3: [Applying elevation](https://m3.material.io/styles/elevation/applying-elevation),
  [Colour system](https://m3.material.io/styles/color/system),
  [Corner radius scale](https://m3.material.io/styles/shape/corner-radius-scale),
  [Type scale tokens](https://m3.material.io/styles/typography/type-scale-tokens),
  [Spacing](https://m3.material.io/styles/spacing),
  [Applying easing and duration](https://m3.material.io/styles/motion/easing-and-duration/applying-easing-and-duration),
  [Usability tactics](https://m3.material.io/foundations/usability).
  Note: m3.material.io requires JavaScript; principle statements were retrieved from the
  official pages' indexed content and shape values cross-checked against Google's official
  `material-components-android` token files on GitHub.
- Microsoft Fluent 2: [Layout](https://fluent2.microsoft.design/layout),
  [Shapes](https://fluent2.microsoft.design/shapes),
  [Colour](https://fluent2.microsoft.design/color),
  [Typography](https://fluent2.microsoft.design/typography),
  [Elevation](https://fluent2.microsoft.design/elevation),
  [Iconography](https://fluent2.microsoft.design/iconography),
  [Motion](https://fluent2.microsoft.design/motion),
  [Design principles](https://fluent2.microsoft.design/design-principles);
  plus [Timing and easing — Windows apps](https://learn.microsoft.com/en-us/windows/apps/design/motion/timing-and-easing).

### Local Tethr state referenced

`src/theme.rs` (palettes, `Palette::card()`, hover/pressed tints, focus ring),
`src/components/button.rs`, `src/components/surfaces.rs`, `src/art.rs` (Lucide outline icons,
24px grid, 1.85 stroke), `src/components/controls.rs` (lime switches),
`src/views/mod.rs` / `settings.rs` (150–180ms ease-out reveals; "Disable transitions" pref),
`src/lib.rs` (`DISPLAY_FONT` used only for numerals/speed). Note: `DESIGN.md:17` still describes
"OpenCode neutral v2 tokens… blue reserved for focus" — the shipped `theme.rs` has since moved
to lime focus/switches; that doc line lags the code.

Contrast ratios quoted in §5 were computed from the hex values in `src/theme.rs` and from
Anthropic's token hexes using the WCAG relative-luminance formula on 2026-12-13.

---

## 2. Findings by principle

### 2.1 Colour philosophy — warm-tinted neutrals do the structural work

- **[Documented]** Structural colour comes from host tokens; brand colour is for accents
  only: "Use host tokens for all structural elements: backgrounds, text, borders, and icons.
  You can use your own brand colors for accents and identity, but the core UI should use the
  provided palette." — [MCP design guidelines](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines)
- **[Documented]** Published host background tokens (light → dark): primary `#FFFFFF` →
  `#30302E`; secondary `#F5F4ED` → `#262624`; tertiary `#FAF9F5` → `#141413`; inverse
  `#141413` → `#FAF9F5`. Text: primary `#141413` ↔ `#FAF9F5`; secondary `#3D3D3A` ↔
  `#C2C0B6`; tertiary `#73726C` ↔ `#9C9A92`. All tokens "automatically adapt to light and
  dark mode". — [MCP design guidelines](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines)
- **[Observed]** anthropic.com and claude.com share one warm grey ramp
  (`--color-gray-050:#faf9f5`, `100:#f5f4ed`, `150:#f0eee6`, `200:#e8e6dc`, `250:#dedcd1`,
  `300:#d1cfc5`, … `950:#141413`); every step has R ≥ G ≥ B — a yellow-warm tint, never a
  blue-cool grey. Themes are named **ivory** (light) and **slate** (dark) over the same ramp:
  ivory = bg `#faf9f5` / secondary `#f0eee6` / tertiary `#e8e6dc`, text `#141413`;
  slate = bg `#141413` / secondary `#1f1e1d` / tertiary `#30302e`, text `#faf9f5`.
  — [anthropic.com](https://www.anthropic.com/) stylesheets; [claude.com](https://claude.com/) stylesheets
- **[Observed]** The warm ramp is used for *surfaces and secondary text*, while semantic
  colour is muted and functional: error `#bf4d43`, info/sky `#6a9bcc`, olive `#788c5d`,
  plus named illustration hues (oat, cactus, heather, fig, coral). — [anthropic.com](https://www.anthropic.com/) stylesheets
- **[Corroboration]** Fluent: neutrals "ground an interface" on surfaces/text, and "lighter
  neutrals on surfaces highlight areas of primary focus" — hierarchy by neutral step, not by
  hue. — [Fluent colour](https://fluent2.microsoft.design/color)
  Apple likewise defines background hierarchy as primary/secondary/tertiary semantic steps
  and label hierarchy primary→quaternary. — [Apple colour](https://developer.apple.com/design/human-interface-guidelines/color)
- **[Inference]** Anthropic never publishes the word "warmth" as a rule (see §6); the warmth
  is in the numbers. The transferable principle is: *tint the neutral ramp a few points toward
  your brand hue so surfaces feel intentional rather than stock-grey.*

**→ For Tethr:** Tethr's ramps are neutral-to-slightly-cool (light panel `#f4f4f5`, dark bg
`#161616`; `src/theme.rs`). Lime is a yellow-green, so a *slight* warm shift of the neutral
ramp (2–4 points toward yellow, e.g. light panel toward `#f5f4f0`, dark raised toward
`#2c2b29`) would make lime feel native instead of applied — the same mechanism Anthropic uses
with clay, without copying ivory/slate hexes or clay itself. Any shift must be re-checked for
contrast (§5). Keeping fully neutral is also defensible; the principle is deliberate tinting,
not a specific hex.

### 2.2 Typography — serif display + sans body, restraint in weights and sizes

- **[Documented]** Anthropic Sans is the interface font (provided by the Claude host at
  runtime via style variables); Anthropic Serif is the *response/display* voice — users can
  pick interface font Default/Anthropic Sans/System/OpenDyslexic/Atkinson Hyperlegible and
  response font "Match interface or Anthropic Serif". — [MCP design guidelines](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines);
  [Appearance settings](https://support.claude.com/en/articles/8887527-customizing-your-appearance-settings)
- **[Documented]** Embedded-app type tokens: `font-sans:"Anthropic Sans, sans-serif"`,
  mono = system monospace; weights only 400/500/600/700; text 12/14/16/20px with line-heights
  1.4/1.4/1.4/1.25; headings 12–36px with line-height tightening to 1.0 at the largest size.
  Prose guidance: "Stick to the three-level size scale of heading, body, and caption, and the
  two weights of regular and emphasized. This creates clear hierarchy without visual noise."
  — [MCP design guidelines](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines)
- **[Observed]** anthropic.com preloads three proprietary families (`AnthropicSans`,
  `AnthropicSerif`, `AnthropicMono` woff2) and pairs them by role: sans = UI/body/headlines,
  serif = display headlines and long-form response text, mono = code and uppercase micro-labels.
  Observed fluid scale (390→1920px viewport): display 48→80px lh 1.12; headline-1 32→61px;
  headline-4 22→28px lh 1.20–1.25; body-1 20→22px lh 1.45; body-3 16→17px lh 1.53; body-4
  14→15px lh 1.50; caption 13px lh 1.54, 11px lh 1.50. Serif variants run one weight lighter
  than sans at the same size (e.g. display serif = regular vs sans = bold). All text classes
  set `font-feature-settings:"pnum" on,"lnum" on,"liga" on"` (proportional lining figures).
  These are marketing-site sizes — they must not be copied into a desktop utility.
  — [anthropic.com](https://www.anthropic.com/) stylesheets
- **[Observed]** claude.com reading measures: `--text-width-body:60ch`, `--text-width-prose:80ch`,
  `--text-width-headline:30ch`. — [claude.com](https://claude.com/) stylesheets
- **[Corroboration]** Apple: minimize typefaces; hierarchy via weight/size/colour; avoid light
  weights at small sizes; loose leading for wide columns, tight leading only for ≤2 lines in
  constrained rows. macOS default 13pt, minimum 10pt. — [Apple typography](https://developer.apple.com/design/human-interface-guidelines/typography)
  Fluent Windows ramp: Caption 12/16, Body 14/20, Body large 18/24, Subtitle 20/28 semibold,
  Title 28/36, Large Title 40/52, Display 68/92; sentence case; avoid all-caps for attention;
  standard text ≥ 4.5:1. — [Fluent typography](https://fluent2.microsoft.design/typography)

**→ For Tethr:** Do **not** import a serif into a GPUI utility. The transferable part is the
*role discipline*: one UI voice (Inter, already decided), three levels (heading/body/caption)
plus one reserved expressive voice. Tethr already has that shape — Inter everywhere, with
`DISPLAY_FONT` reserved for the speedometer/numerals (`src/art.rs`, `src/lib.rs`), which is the
utility analogue of Anthropic's serif-for-display-only rule. Formalise what exists:
caption 11–12px lh≈1.4, body 13px lh≈1.5 (20px, as in buttons), heading 14–15px semibold
lh≈1.25 — mirroring Anthropic's "line-height tightens as size grows" curve at desktop sizes.
Keep sentence case (also [Documented] in Anthropic's button spec: `text-transform:none` —
[link-button spec](https://platform.claude.com/docs/en/manage-claude/oauth-apps/linked-billing/link-button)).

### 2.3 Spacing and whitespace — grouping by space and tone, not lines

- **[Documented]** "Maintain generous padding and logical groupings. Balance information
  density with readability, adapting to viewport constraints." No numeric spacing scale is
  published for product UI. — [MCP design guidelines](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines)
- **[Observed]** anthropic.com spacing tokens: 2/4/8/12/16/24/32/48/64/80/96/128/200px;
  card padding xs 12–16, sm 16–24, md 24–32, lg 48–64 (grows with viewport); section space
  24→96px. Reading column capped at 720px. — [anthropic.com](https://www.anthropic.com/) stylesheets
- **[Corroboration]** Fluent, directly on point for a borderless app: proximity creates
  relationship; "Used correctly, spacing creates logical sections of content on a page
  **without having to use lines or other graphical elements as a divider**"; whitespace "lets
  the eye rest". Global ramp on a 4px base: 0/2/4/6/8/10/12/16/20/24/28/32/36/40/48/52/56.
  — [Fluent layout](https://fluent2.microsoft.design/layout)
  Material's spacing scale is likewise built as multipliers of an 8dp baseline.
  — [Material spacing](https://m3.material.io/styles/spacing)

**→ For Tethr:** This is the strongest external licence for the owner's no-border rule:
group with gaps and tonal fills, reserve the largest gaps for section breaks. Suggested
desktop rhythm on the existing 4px base: intra-group 8px, control-to-label 4–8px,
card padding 16–24px, between-cards/sections 24–32px. Tethr's current 4/6/8/12 insets already
sit on this ramp; the gain is consistency, not generosity copied from marketing pages.

### 2.4 Corner radius — a short, size-linked scale

- **[Documented]** Host radius tokens: xs 4, sm 6, md 8, lg 10, xl 12, full 9999px.
  "Use a limited set of corner radii and border thicknesses to keep your app feeling native."
  — [MCP design guidelines](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines)
- **[Observed]** anthropic.com: `--br-2/4/6/8/12/16/24/32`; buttons use corner-small 6px
  (size-small 8px, medium 10px, large 12px) and pill `999999px` for nav. Larger containers get
  larger radii; radii also step up at wider breakpoints. — [anthropic.com](https://www.anthropic.com/) stylesheets
- **[Corroboration]** Fluent: default 4px; shapes under 32px → 2px; large/XL → 8/12px; tokens
  none 0 / small 2 / medium 4 / large 8 / x-large 12 / circle 50%; skip rounding at screen
  edges and between joined elements. — [Fluent shapes](https://fluent2.microsoft.design/shapes)
  Material scale: 0/4/8/12/16/20/28/32/48/full. — [Material corner radius](https://m3.material.io/styles/shape/corner-radius-scale)

**→ For Tethr:** Anthropic, Fluent, and Material agree on the mechanism — radius grows with
component size, from a short named scale. Adopt exactly that: chips/badges 4, fields/buttons/
tabs 6, cards/panels/menus 8, large sheets/dialogs 12, pills full. Tethr is already close
(buttons 4/6, panels 8, cards 12 in places — `src/components/button.rs`,
`src/components/surfaces.rs`, `src/views/home.rs`), with a few one-off 5/10px values
(e.g. `src/views/settings.rs`, `src/views/home.rs`). Naming five radius tokens and retiring
one-offs is the actionable extract; no visual departure from current Tethr is required.

### 2.5 Surfaces, borders, shadows — tonal separation first (with an honest caveat)

- **[Documented]** Anthropic's host *does* publish borders and shadows for embedded apps:
  border-width regular = **0.5px**; border colours are alpha tints of ink/paper
  (light `#1F1E1D` at 40/30/15%, dark `#DEDCD1` at 40/30/15%); shadow tokens hairline
  `0 1px 2px rgba(0,0,0,.05)`, sm/md/lg up to `0 10px 15px rgba(0,0,0,.10)`.
  — [MCP design guidelines](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines)
- **[Documented]** At the same time, Claude web's default for embedded content is
  **borderless and transparent** (`prefersBorder:false`): "your app looks like part of the
  conversation rather than an embedded box". — [Transparent theming](https://claude.com/docs/connectors/building/mcp-apps/transparent-theming)
- **[Observed]** claude.com ships only very soft shadows (`--shadow-sm:0 2px 8px #0000000a`,
  `--shadow-md:0 4px 20px #0000000a`, `--shadow-lg:0 4px 16px #0000001a` — 4–10% alpha).
  — [claude.com](https://claude.com/) stylesheets
- **[Corroboration]** Material 3: "Material 3's surfaces use tonal difference to indicate
  separation"; tonal difference "shows where one surface ends and another begins" — elevation
  by tone, shadows secondary. — [Applying elevation](https://m3.material.io/styles/elevation/applying-elevation)
  Fluent is the counterpoint: it *does* use shadow-based elevation (and strokes on Windows),
  so Fluent should not be cited as shadowless doctrine — its support for Tethr is the
  spacing-without-dividers rule in §2.3 instead. — [Fluent elevation](https://fluent2.microsoft.design/elevation)

**→ For Tethr:** Be precise about the lineage: "no borders, no shadows, separation by tonal
fill" is **stricter than Anthropic's own product** (which uses 0.5px alpha borders and soft
shadows). It is fully licensed by Material's tonal-elevation principle and Anthropic's own
borderless-hosting preference, and Tethr's `Palette::card()` (dark: `raised` one step above
`panel`; light: `panel` one step below the white page — `src/theme.rs:82-88`) is exactly the
documented Anthropic secondary-background step. Two consequences worth checking: (1) the light
step `#f4f4f5` on `#ffffff` is subtler than Anthropic's `#f0eee6` on white — if cards feel
unbounded in light mode, deepen the card step by one ramp notch rather than adding a border;
(2) hover/pressed state layers (Tethr: black/white alpha 5–10%, `src/theme.rs:58-64`) match
Anthropic's alpha-tint technique for borders/states — keep using alpha tints, not new solid greys.

### 2.6 Iconography — monochromatic, outlined, supportive (not load-bearing)

- **[Documented]** "Use monochromatic, outlined icons that match the host's icon color
  tokens. Icons should support understanding rather than be essential to it."
  — [MCP design guidelines](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines)
- **[Observed]** anthropic.com icons are inline SVG at 16px (inline) and 20px (controls),
  `fill="currentColor"`, thin consistent strokes, chevron/arrow/search glyphs.
  — [anthropic.com](https://www.anthropic.com/)
- **[Corroboration]** Fluent: system icons in Regular (wayfinding) vs Filled (selected state);
  one solid colour per icon; small icons inform but must not be the interaction target; match
  icon size to the tool. — [Fluent iconography](https://fluent2.microsoft.design/iconography)
  Apple: icons must remain legible in both appearances and at larger text sizes.
  — [Apple dark mode](https://developer.apple.com/design/human-interface-guidelines/dark-mode)

**→ For Tethr:** Current practice already matches the documented Anthropic style: Lucide
outline paths, 24px grid, 1.85 stroke, single `currentColor`-equivalent tint (`src/art.rs:21-63`).
Extractable refinements: reserved Filled-style treatment for the *selected* sidebar item only
(Fluent), and always pair an icon with a text label when the action is essential (Anthropic:
icons "support understanding rather than be essential"). The simple geometric app icon and
name-not-logo title bar (owner decisions) are consistent with Anthropic's own observed
typographic wordmark treatment — name as identity, symbol secondary — [anthropic.com](https://www.anthropic.com/).

### 2.7 Motion — short, ease-out entrances, fade for top-level changes, reduced-motion respected

- **[Documented]** Anthropic publishes no product motion spec (§6). For embedded apps it asks
  only for smooth expansion affordances and skeleton loaders over spinners for inline content.
  — [MCP design guidelines](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines)
- **[Observed]** anthropic.com CSS: nav dropdown 0.15s, header logo fade 0.2s, chrome/search
  swap 0.3s with `cubic-bezier(.25,1,.5,1)`; transitions wrapped in
  `@media (prefers-reduced-motion:no-preference)`. claude.com publishes named easings
  (ease-out-cubic/quart/expo…). — [anthropic.com](https://www.anthropic.com/) and [claude.com](https://claude.com/) stylesheets
- **[Corroboration]** Fluent: motion must be functional/natural/consistent; durations quick,
  larger elements get more time; top-level navigation = quick fade, not slide; provide a
  "no motion" setting. — [Fluent motion](https://fluent2.microsoft.design/motion)
  Windows: standard durations 83/167/250ms; entering = Fast Out Slow In
  `cubic-bezier(0,0,0,1)`, exiting = Slow Out Fast In `cubic-bezier(1,0,1,1)`.
  — [Timing and easing](https://learn.microsoft.com/en-us/windows/apps/design/motion/timing-and-easing)
  Material: emphasized easing for most transitions, standard easing for small utility
  transitions. — [Applying easing and duration](https://m3.material.io/styles/motion/easing-and-duration/applying-easing-and-duration)

**→ For Tethr:** Tethr's existing 150–180ms `ease_out_quint` fade/rise reveals
(`src/views/mod.rs:123-124`, `src/views/settings.rs:212-213`) sit squarely inside the Windows
83/167/250ms family and Anthropic's observed 0.15–0.3s range — keep them. Extractable rules:
entrances decelerate, exits accelerate; view switches fade rather than slide; lists that load
show skeletons in final layout rather than spinners (Anthropic-documented). Tethr already has a
"Disable transitions and card reveals" preference (`src/views/settings.rs:271`); honouring the
Windows reduced-motion setting by default, where GPUI exposes it, would complete the pattern
Anthropic observes with `prefers-reduced-motion`.

### 2.8 Density and hierarchy — container-scaled complexity, one primary action

- **[Documented]** Complexity scales with container: inline cards = at most 2 actions (bottom
  of card), at most 4–5 data points, no drill-ins/menus; side panel ≈ half chat width,
  resizable to ~320px; fullscreen for dense tools. "Reveal complexity progressively."
  Prefer visible controls (segmented buttons/toggles) over hidden menus.
  — [MCP design guidelines](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines)
- **[Corroboration]** Apple layout: most important content first (top/leading), alignment +
  indentation convey hierarchy, group related items (negative space counts), progressive
  disclosure; functionality stays constant as space changes, visible amount may change.
  — [Apple layout](https://developer.apple.com/design/human-interface-guidelines/layout)
  Fluent design principle "Built for focus": less visual clutter keeps people "centered, calm,
  and confident". — [Fluent design principles](https://fluent2.microsoft.design/design-principles)

**→ For Tethr:** Anthropic's own system is *not* uniformly low-density — density is a function
of container, which licenses a dense desktop utility without matching marketing-site airiness.
Transfer: one primary action per card/view, secondary actions as visible segmented/toggle
controls rather than buried menus, settings grouped behind disclosure. Tethr's sidebar +
card layout already follows this; the discipline to enforce is the 2-action/4–5-data-point
budget for confirmation cards (e.g. incoming-transfer prompts, per `DESIGN.md` product contract).

### 2.9 Accent restraint — brand colour is an identity signal, not a fill for everything

- **[Documented]** Anthropic's example button is inverse-neutral, not brand-coloured:
  `background: var(--color-background-inverse)` with inverse text; brand colour is allowed for
  "accents and identity" while structure uses the host palette.
  — [MCP design guidelines](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines)
- **[Documented]** In the one fully-specified Anthropic component, Clay `#D97757` fills
  **only the spark logo path**; the button fill is white/`#141413` with a neutral border
  (`#87867F`/`#73726C`) and inverse-neutral hover (`#F5F4ED`/`#262624`).
  — [Link-button spec](https://platform.claude.com/docs/en/manage-claude/oauth-apps/linked-billing/link-button)
- **[Observed]** On anthropic.com the primary button is likewise inverse-fill
  (slate on ivory, ivory on slate; hover shifts one warm step), and `--background-clay`
  exists as a token but Clay is not the marketing UI's button colour; the press kit ships the
  Claude Spark in Clay and all other logos in Slate/Ivory/One-color only.
  — [anthropic.com](https://www.anthropic.com/) stylesheets; [press-kit](https://www.anthropic.com/press-kit)
- **[Corroboration]** Fluent: brand colour used sparingly; "Avoid overusing brand colors or
  using them on large surfaces as they can dilute a hierarchy"; semantic colours are for
  feedback, never decoration. — [Fluent colour](https://fluent2.microsoft.design/color)
  Apple: never use the same colour to mean two things (brand colour for interactivity *and*
  for static text is the cited anti-pattern); don't rely on colour alone.
  — [Apple colour](https://developer.apple.com/design/human-interface-guidelines/color)

**→ For Tethr:** Keep lime in the Clay *role*, never Clay itself: mark/progress/selection/
focus/active-state. Tethr already does this (lime = switch-on, selection at 30% alpha,
speedometer arc, focus family — `src/theme.rs:66-68`, `src/components/controls.rs:80`,
`src/art.rs:113-137`) with primary buttons neutral (`contrast` fill,
`src/components/button.rs:66-68`). One caution: lime sits close to Tethr's semantic success
greens (`#198b43`/`#6bd586`); per Apple's same-colour rule, lime must keep one meaning
(brand/active-now) and success must keep its own colour + label/icon. Also see the contrast
finding in §5: light-mode lime `#65a30d` on white is 3.09:1 — fine for fills/graphs, not for
small text; the darker focus lime `#4d7c0f` (4.99:1) is the text-safe member of the family.

### 2.10 Dark mode — a designed palette, not an inversion

- **[Documented]** "All views must support both light and dark themes. Use the host's style
  tokens, which adapt automatically, and never hardcode colors. Test both modes."
  — [MCP design guidelines](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines)
  Claude itself offers System/Light/Dark as a first-class setting.
  — [Appearance settings](https://support.claude.com/en/articles/8887527-customizing-your-appearance-settings)
- **[Observed]** Anthropic's dark palette is not inverted light: dark primary background is
  `#30302E` (lighter than dark tertiary `#141413`), i.e. the *page* sits mid-ramp and cards go
  darker — the reverse stacking of light mode. Accent Clay is identical in both modes
  (`#d97757`), with a darker hover `#c6613f`. — [MCP design guidelines](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines);
  [claude.com](https://claude.com/) stylesheets
- **[Corroboration]** Apple: dark colours "aren't necessarily inversions"; dimmer backgrounds,
  brighter foregrounds; minimum 4.5:1, strive 7:1 for small text; semantic adaptive colours.
  — [Apple dark mode](https://developer.apple.com/design/human-interface-guidelines/dark-mode)
  Material: built-in dark scheme with lighter accent tones on dark surfaces; 26+ colour roles
  so contrast is systematic, not per-component. — [Material colour system](https://m3.material.io/styles/color/system)

**→ For Tethr:** Tethr already designs both palettes separately and lightens lime for dark
(`#65a30d` → `#a3e635`, `src/theme.rs:111,139`) — the correct pattern. The transferable check
is stacking direction: in dark mode Tethr cards step *up* (`raised` on `panel` on `bg`), in
light mode they step *down* (`panel` below white `bg`). Both are legitimate; what matters is
that each step stays perceptible without borders (see §2.5) and that faint text still passes
contrast on the raised step (see §5 — currently the one failing case).

---

## 3. Recommended applications for Tethr (consolidated)

Ordered by leverage; all compatible with the owner's constraints. No code was changed for this
research — items reference current files for the implementer.

1. **Name the token scales you already half-have.** Radius: 4/6/8/12/full (§2.4). Spacing:
   4px-base ramp with grouped 8 / section 24–32 steps (§2.3). Type: caption/body/heading ×
   regular/emphasized in Inter only (§2.2). This is Anthropic's documented "limited set"
   mechanism applied to Tethr's existing values — consistency gain, no identity change.
2. **Fix the two contrast failures** (§5): faint text on raised/panel fills, and any small
   lime text in light mode. Use muted for body-secondary text; reserve faint for large or
   non-essential text; use `focus` lime for lime-coloured text.
3. **Decide the neutral tint deliberately.** Either keep the current neutral greys or warm
   them 2–4 points toward lime's yellow-green (§2.1). Re-run contrast after either choice.
   Do not import Anthropic ivory/slate hexes wholesale — that would borrow a competitor's
   identity for negligible gain.
4. **Hold the accent budget.** Lime = brand/active-now only (selection, progress, focus,
   switch-on, active nav); primary buttons stay inverse-neutral; success keeps its own
   green + text/icon (§2.9). One primary action per card (§2.8), with the 2-action /
   4–5-data-point budget for confirmation surfaces.
5. **Keep tonal-only separation, tune the light step.** If light-mode cards read as unbounded,
   deepen `card()` in light by one warm-neutral notch instead of adding borders/shadows
   (§2.5). Keep hover/pressed as alpha tints (already Anthropic's technique).
6. **Motion:** keep 150–180ms ease-out entrances; fade (don't slide) on top-level view
   changes; skeleton-in-final-layout for loading lists; default to reduced motion when the
   Windows setting asks for it, keeping the existing in-app opt-out (§2.7).
7. **Icons:** keep Lucide outline single-colour; add filled treatment only for selected
   sidebar state; essential actions always carry labels (§2.6).
8. **Focus:** keep the 2px ring with 2px gap (`src/theme.rs:154-175`) — it independently
   matches Anthropic's documented focus geometry (2px outline, 2px offset, 2px ring —
   [link-button spec](https://platform.claude.com/docs/en/manage-claude/oauth-apps/linked-billing/link-button)).

Explicitly **not** recommended: copying Clay `#D97757` anywhere; importing Anthropic Serif
into utility UI; marketing-page type sizes/spacing; adopting Anthropic's 0.5px borders or soft
shadows (owner constraint, and unnecessary given Material tonal elevation + Fluent
spacing-without-dividers licences).

## 4. What Anthropic does NOT publish (not found / not published)

Checked 2026-12-13. Absence claims are bounded to the sources in §1.

- **No public design-token system for claude.ai or the Claude Console as products.**
  The only published Anthropic token set is the MCP host style-variable table for apps
  *embedded in* Claude ([design guidelines](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines));
  whether claude.ai/Console internals use identical values is not stated. No token JSON,
  Figma kit for the product UI, spacing scale, or motion spec is published by Anthropic
  (the Figma file linked in the MCP guidelines is a third-party-hosted community file for
  MCP-app developers, not an Anthropic product-UI kit).
- **No brand-guidelines page or written brand rules.** `anthropic.com/brand`, `/press`,
  `/media`, `/newsroom` all return 404 (verified by HEAD request). `/press-kit` is a ZIP of
  logo/headshot/bio assets with no guidelines document inside (contents listed §1).
- **Fonts are proprietary and their licence/specimen is not retrievable.** `AnthropicSans/
  Serif/Mono` ship as served woff2 (`AnthropicSans_Roman_Web` etc.); the docs link to
  `brand.anthropic.com/typography` for downloads, but that JS app returned no extractable
  text, so no specimen, weights licence, or rules could be verified.
- **The `anthropics/skills` typography claim is contradicted by the products.**
  That file says headings = Poppins, body = Lora; the shipped sites and Claude host use
  Anthropic Sans/Serif ([anthropic.com](https://www.anthropic.com/);
  [MCP guidelines](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines)).
  Treat that skill's font section as stale/example content; its colour list *is* corroborated
  by the observed tokens.
- **No published philosophy statements** such as "warmth", "editorial", or shadow/border
  doctrine were found on anthropic.com, claude.com/docs, or support.claude.com pages checked.
  "Warm neutrals" in this document is an [Inference] from measured hex values, not a quote.
- **No published icon grid/stroke spec** — only the prose rule "monochromatic, outlined"
  ([design guidelines](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines)).
  Stroke weights/sizes in §2.6 are observed.
- **claude.ai and the Console were not directly inspectable** (403 / login wall). Any claim
  about their internal spacing, density, or motion beyond the docs above would be invention
  and is therefore excluded.

## 5. Accessibility numbers (computed for this research)

WCAG contrast (relative luminance), computed 2026-12-13 from hex values in `src/theme.rs`
and Anthropic's tokens. Thresholds: 4.5:1 normal text, 3:1 large text/UI components —
[Fluent colour/accessibility](https://fluent2.microsoft.design/color),
[Apple dark mode](https://developer.apple.com/design/human-interface-guidelines/dark-mode)
(strive 7:1 for small text). Anthropic requires WCAG AA minimum for embedded apps
([design guidelines](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines)).

| Pair | Ratio | Verdict |
|---|---|---|
| Tethr dark text `#fafafa` on `#161616` | 17.34 | Pass (AAA) |
| Tethr dark muted `#aeaeae` on `#161616` / on raised `#2c2c2c` | 8.16 / 6.29 | Pass |
| Tethr dark faint `#808080` on `#161616` / on raised `#2c2c2c` | 4.58 / **3.54** | Pass on page, **fail on cards** |
| Tethr light text `#161616` on white | 18.10 | Pass (AAA) |
| Tethr light muted `#5c5c5c` on white / panel `#f4f4f5` | 6.69 / 6.08 | Pass |
| Tethr light faint `#767676` on white / panel `#f4f4f5` | 4.54 / **4.13** | Pass on page, **fail on cards** |
| Tethr light lime `#65a30d` on white | **3.09** | Large/graphic only — not small text |
| Tethr light focus-lime `#4d7c0f` on white | 4.99 | Pass for text |
| Tethr dark lime `#a3e635` on `#161616` / on raised | 12.00 / 9.26 | Pass |
| Anthropic ink `#141413` on ivory `#faf9f5` | 17.50 | Pass (AAA) |
| Anthropic muted `#5e5d59` on ivory / `#87867f` on slate | 6.26 / 5.04 | Pass |
| Anthropic Clay `#d97757` on ivory / on slate | **2.96** / 5.90 | Fails as light-mode text — consistent with its observed spark-only role |

## 6. Bottom line for Tethr

Anthropic's transferable design intelligence is not a colour or a font — it is a set of
restraints: warm-tinted semantic neutrals carry structure; one brand accent is rationed to
identity moments; type hierarchy uses few sizes/weights with line-height doing the work;
density scales with container; surfaces separate by tone; motion is short ease-out fades.
Every one of those mechanisms maps cleanly onto Tethr's existing lime, Inter, borderless,
shadowless tonal system — most are already implemented in `src/theme.rs` and the components
around it. The remaining work is naming the scales, fixing two contrast edges, and keeping
lime's meaning singular.
