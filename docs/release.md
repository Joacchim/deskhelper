# Releasing deskhelper

How to send a version to the PCs, promote it to the group, and rotate the signing key. The
design is in `docs/design/guide/architecture.md`: D11, D28, D30, D37, D41–D43.

## Before the first release

- The release machine has `cargo-xwin`, `cargo-tauri`, `trunk`, `nsis`, `osslsigncode`, `openssl` and `gh`, signed in to GitHub.
- The signing key exists, outside the repository: `cargo xtask cert new --out <folder>`.
- Its certificate is in `release/trust.json`: `cargo xtask trust add <folder>/deskhelper-release-YYYY-MM.pem`, committed.

## A release candidate, for the pilot PC

1. Commit and push the work; wait for CI to be green on that commit.
2. `cargo xtask release 0.2.0-rc.1 --key <folder>/deskhelper-release-YYYY-MM.pfx`
   - It asks for the key's password, builds `HEAD` with the version `0.2.0-rc.1` in a separate worktree, signs the app, the Updater and the installer, and drafts the GitHub release `v0.2.0-rc.1` with the installer and `release.json`.
   - `--local` stops before the draft; the files are in `target/dist/v0.2.0-rc.1/`.
3. On GitHub, publish the draft. The pilot PC installs it within 24 h, or at its next sign-in.
4. Check on the pilot PC: the about screen shows `0.2.0-rc.1`.

A candidate that fails is replaced by `rc.2` from a fixed commit; nothing is withdrawn.

## Promotion to the group

1. `cargo xtask release 0.2.0 --from v0.2.0-rc.1 --key <…>.pfx`: the same commit, as a final version.
2. Publish the draft. Every PC on `group`, and the pilot PC, installs it.

## Rotating the signing key

Start at least 3 months before the certificate expires; `release` refuses a key that close to expiry except for a bridge.

1. `cargo xtask cert new --out <folder>`, then `cargo xtask trust add <new>.pem`; commit.
2. **Bridge:** release that commit signed with the **old** key, with `--bridge`. PCs install it and trust both certificates.
3. Wait until every PC reports the bridge version on its about screen.
4. Remove the old certificate from `release/trust.json`; commit.
5. **Switch:** release that commit signed with the **new** key. PCs install it and drop the old certificate.

The switch cannot be undone by an update. Until it reaches every PC, the old key can still sign a release they accept.

## Installing on a new PC

Send the installer of the latest final release with the printed sheet, `docs/install-sheet.md`. The person runs it once; updates need nothing from them.

## When an update does not arrive

On the PC, as an administrator:

- `%ProgramData%\deskhelper\diag\YYYY-MM-DD.log`: each check, the release chosen, the verdict and its reason, the installer's exit code.
- `schtasks /query /tn deskhelper\update-check /v`: the last run and its result.
- `schtasks /run /tn deskhelper\update-check`: checks now.

Rolling back is releasing a higher version from the older commit; the Updater never installs a lower one.
