# Third-party notices

Every dependency and every piece of copied or embedded material is listed here with its licence and use. CI will check dependencies against this list (added with the licence job).

| Name | Licence | Use | Where |
| --- | --- | --- | --- |
| Bravura (SMuFL music font, Steinberg Media Technologies GmbH) | SIL Open Font License 1.1 | Clefs, noteheads, accidentals, time signatures, pedal marks in the Edit view. A trimmed copy with the needed glyphs only. | `assets/fonts/bravura/` (licence text in `OFL.txt`) |
| Manrope and Urbanist (via @fontsource-variable) | SIL Open Font License 1.1 | JAMM Lux text and display fonts, bundled with the app | `apps/desktop/ui` dependencies |
| Tauri 2 | MIT or Apache 2.0 | Desktop shell and installer | `apps/desktop/src-tauri` |
| JUCE 8 | AGPLv3 or commercial (licence decision pending) | Audio engine sidecar | `engine/` (downloaded at build time) |
| React, Vite, Vitest, TypeScript | MIT or Apache 2.0 | UI and tooling | `apps/desktop/ui` |
| JAMM Lux design tokens | The user's own design system | Theme | `apps/desktop/ui/src/theme/jamm-lux.tokens.json` |

## Not used, on purpose

- **MuseScore** (GPL v3): studied as a reference only. No code is copied while closed source is an option for this app.

## Pending

- The app's own licence (AGPLv3 or closed source) is undecided and is decided before the first public release.
