# Audio engine (JUCE sidecar)

`gridscore-engine` is a small C++ program the app starts in the background. It owns the audio device and will later own MIDI, the sampler and VST3 plugins. A crash in the engine never takes the score with it: the app restarts the engine (up to 3 times a minute) and carries on.

## Talking to the app

Commands come in on stdin and events go out on stdout as length-prefixed frames. `src/ipc/protocol.h` is the C++ side; `crates/ipc` is the Rust side. Both test the same byte vectors, and CI runs the Rust client against the built engine. When stdin closes, the engine exits.

The architecture doc plans a named pipe plus a shared-memory ring buffer. Phase 0 uses the child process's own pipes, which is the same idea with less setup. The ring buffer comes in Phase 4 (playback), where note events need it.

## Build

```
cmake -S engine -B engine/build -G "Visual Studio 17 2022" -A x64
cmake --build engine/build --config Release
ctest --test-dir engine/build -C Release
engine/build/gridscore-engine_artefacts/Release/gridscore-engine.exe --list
```

CMake downloads JUCE 8.0.15. To use a local JUCE checkout, add `-DGRIDSCORE_JUCE_DIR=path/to/JUCE`.

For `pnpm tauri dev`, copy the built exe to `apps/desktop/src-tauri/binaries/gridscore-engine-x86_64-pc-windows-msvc.exe`.

## ASIO

Windows Audio (WASAPI) works out of the box. ASIO needs Steinberg's ASIO SDK, which is not bundled here:

```
cmake -S engine -B engine/build -DGRIDSCORE_ASIO=ON -DGRIDSCORE_ASIO_SDK_DIR=C:/path/to/asiosdk
```

Licence note: the ASIO SDK comes under Steinberg's own licence (free, needs their agreement) or, in recent versions, GPL v3. GPL v3 only fits if GridScore itself is open source. This ties into the open licence decision, so ASIO is off until that is settled.

## Licence

JUCE 8 is AGPLv3 or commercial (Starter is free up to USD 20k revenue a year). See the architecture doc's licence section.
