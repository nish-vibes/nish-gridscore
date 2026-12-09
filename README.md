# NiSH GridScore

Windows desktop score editor with a MIDI-edit overlay drawn on the staff. Project files use the `.nishgrid` extension.

Status: Phase 0 (Foundation), Phase 1 (Core model) and the first pass of Phase 2 (Edit view). The architecture doc and build plan are the source of truth.

## Layout

| Path | What |
| --- | --- |
| `crates/pitch-resolver` | Written note to MIDI pitch: accidentals, ties, key, clef, ottava, transposition |
| `crates/layout-prop` | Proportional layout for the Edit view: rows, noteheads, stems, ledger lines, accidentals, bar marks |
| `crates/score-model` | The score: entities, commands with undo, snapshots, the `.nishgrid` file |
| `crates/ipc` | Messages between the app and the audio engine, the frame format, and the client that starts and restarts the engine |
| `engine` | JUCE audio engine sidecar (C++); see `engine/README.md` |
| `apps/desktop/ui` | React and TypeScript front end with the JAMM Lux theme (`scripts/gen-tokens.mjs` turns the tokens JSON into CSS) |
| `apps/desktop/src-tauri` | Tauri 2 shell (Rust); its own Cargo workspace so the core crates build without it |
| `assets/fonts/bravura` | Bravura music font (subset) and its licence |
| `.github/workflows/build.yml` | CI on `windows-latest` |

Phase 0 still open: ASIO (needs the ASIO SDK and the licence decision) and the licence check in CI.

## Develop

```
cargo test --workspace
pnpm install
pnpm tokens:check
pnpm --filter ui test
pnpm tauri dev
```

## Licence

Not yet decided (AGPLv3 or closed source). Until then, all rights reserved. See `THIRD-PARTY-NOTICES.md` for what is built in.
