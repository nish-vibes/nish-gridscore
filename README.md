# NiSH GridScore

Windows desktop score editor with a MIDI-edit overlay drawn on the staff. Project files use the `.nishgrid` extension.

Status: Phase 0 (Foundation), piece 1. The architecture doc and build plan are the source of truth.

## Layout

| Path | What |
| --- | --- |
| `crates/ipc` | The messages between the app and the audio engine, and the frame format |
| `assets/fonts/bravura` | Bravura music font (subset) and its licence |
| `.github/workflows/build.yml` | CI on `windows-latest` |

Coming in the next pieces of Phase 0: the Tauri 2 shell with the JAMM Lux theme (`ui`, `src-tauri`), the JUCE audio engine (`engine`), the installer.

## Develop

```
cargo test --workspace
```

## Licence

Not yet decided (AGPLv3 or closed source). Until then, all rights reserved. See `THIRD-PARTY-NOTICES.md` for what is built in.
