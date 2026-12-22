# deskhelper

A Windows 11 guide for people who don't master their computer: it shows each step with a box on the screen and a voice, and never acts in their place. The design lives in [`docs/design/guide/`](docs/design/guide/).

## Prerequisites

- Rust through `rustup`; `rust-toolchain.toml` pins the version and the Windows and wasm targets.
- On Linux, the ALSA headers for the audio crate: `libasound2-dev` on Debian and Ubuntu.
- For the Windows check on Linux: `cargo install cargo-xwin`.
- For the panel: `cargo install trunk`.

## Usage

```sh
cargo xtask gate      # format, lints, tests, Windows check, panel build
cargo test --workspace
```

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
| `xtask` | `gate`, `cert new`, `manifest`. |

The full crate map, Windows adapters included, is in the architecture's Software design section.

## Contributing

See [`CONTRIBUTING.md`](CONTRIBUTING.md).
