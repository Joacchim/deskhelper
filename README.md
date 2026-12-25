# deskhelper

A Windows 11 guide for people who don't master their computer: it shows each step with a box on the screen and a voice, and never acts in their place. The design lives in [`docs/design/guide/`](docs/design/guide/).

## Prerequisites

- Rust through `rustup`; `rust-toolchain.toml` pins the version and the Windows and wasm targets.
- On Linux, the ALSA headers for the audio crate: `libasound2-dev` on Debian and Ubuntu.
- For the Windows crates on Linux: `cargo install cargo-xwin`, and `clang` and `llvm` from the system's packages.
- For a release: `cargo install tauri-cli`, and `nsis`, `osslsigncode` and `gh` from the system's packages; the steps are in `docs/release.md`.
- For the panel: `cargo install trunk`.

## Usage

```sh
cargo xtask gate      # format, lints, tests, Windows check, panel build
cargo test --workspace
```

### Trying a session without Windows

`dh-try` plays a session in the terminal on the recorded pages of `scenarios/pay-bill.pages.json`, with the shipped Guide and your own provider. You read deskhelper's sentences and the box's position, answer by typing, and click with `/click <ref>`.

```sh
DH_TRY_KEY=<your key> cargo run -p dh-try -- --provider mistral    # or blade, openai
cargo run -p dh-try -- --route scenarios/pay-bill.json             # the M2 step list, no model
cargo run -p dh-try -- --help
```

- Learned routes, the session log and an optional `profile.json` live in `~/.local/share/dh-try`; a second session for the same goal replays the learned route.
- `--voice` speaks and listens through the provider; it needs speech and transcription models, which only the `openai` preset assigns.
- No screenshot is sent: the pages have no pixels, so the model gets the element list only.
- `--show-replies` prints each reply of the model as it came, to see what a rejected reply held.
- `/type <ref>` fills a field and gives it the focus; a password field stays unreported, as Windows does.
- The helper summary's PDF is written to `documents/` in that folder, and its draft is printed; `--no-mail` acts as a PC without a mail program, so the sending is guided instead.

## Crates

| Crate | Owns |
|---|---|
| `dh-types` | Every contract exchanged between components. |
| `dh-text` | Every fixed French sentence, by key (`fr.toml`). |
| `dh-ports` | Traits for every outside capability, and their fakes (feature `fakes`). |
| `dh-guide` | The session state machine, its playback of step lists, and the runner that executes its commands. |
| `dh-check` | The Step Checker: target resolution, before-checks, reveal hints, the settled after-check. |
| `dh-redact` | Which areas of a capture are blacked out, and the masking itself. |
| `dh-safety` | The Safety Gate: fixed local rules that rate routes, plans and steps. |
| `dh-model` | The Model Gateway: prompts, strict reply parsing, model tests, provider presets, the HTTP transport. |
| `dh-speech-provider` | Speaking and listening through the provider's speech and transcription models; microphone and speakers through `cpal`. |
| `dh-store` | Versioned JSON files written whole, the session log, and dated-log pruning. |
| `dh-update` | The Updater's decisions: release choice, package verdict, trust-root sync, `check` and `apply`. |
| `dh-win-system` | Windows adapters for the Updater: signatures, the machine Root store, sign-in sessions, and the installer's setup. |
| `dh-update-task` | The Updater program the SYSTEM tasks and the installer run. |
| `dh-panel` | The panel and help button screens, built to wasm by Trunk. |
| `dh-app` | The Tauri shell: windows, tray, shortcut, about screen, closing for an update. |
| `dh-try` | A terminal session on recorded pages with a real provider, for trying the Guide without Windows. |
| `xtask` | `gate`, `cert new`, `trust add`, `release`, `manifest`. |

The full crate map, Windows adapters included, is in the architecture's Software design section.

## Contributing

See [`CONTRIBUTING.md`](CONTRIBUTING.md).
