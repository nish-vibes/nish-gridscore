# NiSH GridScore

Windows desktop score editor with a MIDI-edit overlay drawn on the staff. Project files use the `.nishgrid` extension.

Status: Phase 0 (Foundation) pieces 1–2 and Phase 1 (Core model). The architecture doc and build plan are the source of truth.

## Layout

| Path | What |
| --- | --- |
| `crates/pitch-resolver` | Written note to MIDI pitch: accidentals, ties, key, clef, ottava, transposition |
| `crates/score-model` | The score: entities, commands with undo, snapshots, the `.nishgrid` file |
| `crates/ipc` | The messages between the app and the audio engine, and the frame format |
| `apps/desktop/ui` | React and TypeScript front end with the JAMM Lux theme (`scripts/gen-tokens.mjs` turns the tokens JSON into CSS) |
| `apps/desktop/src-tauri` | Tauri 2 shell (Rust); its own Cargo workspace so the core crates build without it |
| `assets/fonts/bravura` | Bravura music font (subset) and its licence |
| `.github/workflows/build.yml` | CI on `windows-latest` |

Coming in the next pieces of Phase 0: the JUCE audio engine (`engine`), the sidecar link and the ASIO test tone.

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
