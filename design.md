# Omega VI website design

The site (`site/`, published with GitHub Pages) looks like the launcher. Colours and type come
from `tools/omega-launcher/ui/app.css`, its default "Omega purple" theme.

## Colour

| Token | Value | Use |
|---|---|---|
| `--bg` / `--bg2` / `--bar` | `#100c18` / `#171122` / `#0c0912` | page, top glow, top bar |
| `--panel` / `--panel-solid` / `--input` | `rgba(30,23,46,.82)` / `#211930` / `#140f1e` | cards, code, fields |
| `--accent` / `--accent-soft` / `--violet` | `rgb(190,120,255)` / `#dcb8ff` / `rgb(122,92,255)` | links, active tab, primary button (accent to violet gradient, ink `#1b0a2e`) |
| `--line` | `rgba(160,130,200,.16)` | borders |
| `--ink` / `--muted` / `--faint` | `#f1eaf6` / `#c9bdd8` / `#a294b4` | text |
| `--good` / `--warn` / `--bad` | `#7fe6b4` / `#f4c46c` / `#f07185` | Nightly, cautions, errors |

Soft blurred glows (`#5b2fa0`, `#3b2a8f`, `#8a3fb8`) sit behind the page. The logo's pink and
orange stay in the logo.

## Type and shape

- Headings: Segoe UI Variable Display, then Segoe UI, system-ui. Body: Segoe UI Variable Text, 15px/1.5.
  Hashes, commit bodies and tags: ui-monospace, Consolas. No web fonts.
- Nothing italic or slanted.
- Cards: 12px radius, 1px `--line` border, and a short accent bar on the top left edge of main cards.
- Motion: 120 / 220 / 380 ms, only opacity and transform, none under `prefers-reduced-motion`.
- Focus is always visible. One column below 860px, no sideways page scrolling at 360px.

## Voice

Plain and short. Say that no game files are included and that the project is not affiliated with
the game's developer or publisher.

## Commit tags

Subjects are written `type(scope): summary`. The site turns them into tags.

| Type | Meaning | Colour |
|---|---|---|
| `feat` | something new for the player | accent |
| `fix` | a bug fixed | good |
| `perf` | faster or less memory | warn |
| `docs` | notes and documents | muted |
| `test` | tests and benches | violet |
| `build` | build, CI, releases | faint |
| `chore` | upkeep with no visible change | faint |

Scopes: `gpu`, `shader`, `rt`, `memory`, `audio`, `input`, `runner`, `launcher`, `site`, or another
short area name. Older commits without a type show no tag.

Commit cards list NitricAcidDev first, then any agent. Faces follow that same order.
