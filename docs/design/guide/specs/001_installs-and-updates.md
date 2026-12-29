# M1 deskhelper installs itself and keeps itself up to date

The person installs deskhelper alone and sees the help button, and the signing key can be rotated by update. The guide guides nothing yet: the help button answers with one fixed sentence.

Delivers F01, F04, F05.

## Deliverables

### Workspace and gate

- The workspace of the repository layout in the architecture, with only the crates M1 needs: `dh-types`, `dh-text`, `dh-ports`, `dh-guide`, `dh-store`, `dh-update`, `dh-win-system`, `dh-panel`, `dh-app`, `dh-update-task`, `dh-testapp`, `xtask`.
- `rust-toolchain.toml`, `README.md`, `CONTRIBUTING.md`, clippy lints `unwrap_used` and `expect_used` denied outside tests.
- `cargo xtask gate`: the commands listed in Build and gate. A step whose tool is missing on the machine fails with the install command, never passes silently.
- `.github/workflows/ci.yml`: a Linux job running the gate, and a Windows job running T3.

### Core crates

- **`dh-types`:** `ReleaseManifest`, `Channel` (`pilot` | `group`), `Version` (semver, ordering of release candidates below their final), `UpdateReady`, `ChannelFile`.
- **`dh-text`:** the catalogue `fr.toml` and `TextKey`. M1 keys: `help_not_yet`, `about_version`, `channel_label`.
- **`dh-ports`:** `Clock`, `FileTrust`, `TrustStore`, `UpdateFeed`, `ProgramControl`, `PortError`, and their fakes behind the `fakes` feature.
- **`dh-guide`:** the state machine reduced to `Idle`. `HelpPressed` answers `Say(help_not_yet)`. `Guide::is_idle()` tells the app when it may close for an update.
- **`dh-store`:** atomic JSON write (temporary file then replace) with `schema_version` handling per D38, and pruning of dated log files older than 30 days.
- **`dh-update`:** every decision of the Updater, run against the ports:
  - `choose(installed, channel, releases) -> Choice`: the newest eligible version above the installed one, `pilot` taking release candidates and `group` only finals, and the oldest bridge release in between when one exists (D30);
  - `verdict(manifest, file, trust) -> Accepted | Refused(reason)`: sha256 equal to the manifest, valid signature, signer thumbprint in the trust list, file version equal to the manifest;
  - `trust_sync(list, roots) -> (add, remove)`: adds every listed certificate, removes every root whose subject starts with `CN=deskhelper release` and that the list does not hold, and never touches any other root;
  - `check(ports)` and `apply(ports)`: the two task runs of D41 and D42, with every step written to the Updater's diagnostics;
  - the `UpdateFeed` adapter on the GitHub Releases API.

### Windows crates

- **`dh-win-system`:** `FileTrust` on WinVerifyTrust, `TrustStore` on the machine Root store, `ProgramControl` on WTS sessions and `CreateProcessAsUser`, scheduled-task registration with the security descriptor of D41, folder permissions on `%ProgramData%\deskhelper\updates\`, and the HKLM Run entry.
- **`dh-update-task`:** subcommands `check`, `apply`, `register` and `unregister`. The installer runs `register` after installing and `unregister` before uninstalling.
  - `apply` first copies itself to `%ProgramData%\deskhelper\dh-update-task-apply.exe` and runs from the copy, so the installer can replace `dh-update-task.exe`. The copy lives outside `updates\`, which `apply` empties while the copy runs.
- **`dh-app`:** Tauri shell with single instance (D16), the help button window always on top, the app icon, the global shortcut, the about screen with the hidden channel switch (D43), and the `update-ready.json` watch (D42). Its manifest sets `uiAccess="true"`.
- **`dh-panel`:** the help button and the about screen in look B, from the panel looks canvas.
- **`dh-testapp`:** a Win32 window with known controls, and a probe telling whether the desktop is interactive (D36).

### Release tooling

- `cargo xtask cert new`: a self-signed code-signing certificate valid 2 years, subject `CN=deskhelper release YYYY-MM`, key in a password-protected file outside the repository.
- `cargo xtask release <version> [--bridge]`: refuses a certificate expiring within 3 months unless `--bridge`; builds, signs the programs, builds the installer, signs it, writes `release.json`, and drafts the GitHub release.
- `release/trust.json`: the public certificates the Updater trusts, compiled into `dh-update-task`.
- `docs/release.md`: the runbook for a release, a promotion to `group`, and a rotation.
- `docs/install-sheet.md`: the printed French sheet that walks the person past SmartScreen (D11).

## Update runs

```mermaid
sequenceDiagram
    participant T as Scheduler
    participant U as dh-update
    participant F as UpdateFeed
    participant W as FileTrust
    participant P as ProgramControl
    T->>U: check
    U->>F: releases()
    U->>U: choose(installed, channel, releases)
    U->>F: download(installer)
    U->>W: sha256, signer
    U->>U: verdict
    U->>U: write update-ready.json, or delete the file
    T->>U: apply (started by deskhelper)
    U->>P: running_sessions()
    U->>U: write apply-noted
    Note over U: deskhelper sees apply-noted and exits
    U->>P: wait up to 60 s for each to end
    U->>W: verdict again
    U->>P: run_installer(/S)
    U->>P: open_in(each noted session)
```

## Persisted entities

| Entity | Questions |
|---|---|
| `shared\channel.json` | **Creation:** the panel's hidden setting, sole writer; an absent file means `group`. SYSTEM never writes in `shared\`, so a file an account planted there is never written through. **Expiry:** removed by `unregister`. **Re-entry:** rewritten whole. **Weight:** n/a, one per PC. **Cascade:** uninstall removes it. **Race:** atomic replace; two panels in two sessions write the same whole file, the last one wins. |
| `updates\` installer | **Creation:** `check`, sole writer. **Expiry:** deleted after a successful `apply`, on refusal, and replaced when a newer release is chosen. **Re-entry:** `check` skips the download when the file's sha256 already equals the manifest. **Weight:** n/a. **Cascade:** `unregister` deletes the folder. **Race:** `check` and `apply` share a lock file in `%ProgramData%\deskhelper\`; the second waits up to 5 minutes, then exits for the next trigger. |
| `apply-noted` | **Creation:** `apply`, sole writer, once it has noted the sessions running deskhelper. **Expiry:** removed when `apply` ends, however it ends. **Re-entry:** `apply` removes a leftover before its first look; it holds the time `apply` noted the sessions, and deskhelper ignores a marker noted before its own request, so a crashed `apply` cannot make it exit unnoted. **Weight:** n/a, one timestamp. **Cascade:** `unregister` deletes the root folder. **Race:** the same lock as the installer. |
| `update-ready.json` | **Creation:** `check`, sole writer. **Expiry:** deleted by `apply` after installing, and by `check` when nothing is eligible. **Re-entry:** rewritten whole with the same content. **Weight:** n/a. **Cascade:** deleted with the installer it names. **Race:** the same lock as the installer. |
| Trusted roots | **Creation:** `register` applies `trust_sync`, sole writer. **Expiry:** a root not in the installed list is removed at the next `register`. **Re-entry:** `trust_sync` returns nothing to do when the store already matches. **Weight:** n/a. **Cascade:** `unregister` removes every `CN=deskhelper release` root. **Race:** only the installer runs `register`, one at a time. |
| Scheduled tasks and Run entry | **Creation:** `register`, sole writer. **Expiry:** `unregister`. **Re-entry:** `register` replaces an existing task of the same name. **Weight:** n/a. **Cascade:** uninstall. **Race:** as trusted roots. |
| Diagnostics | **Creation:** each process writes its own folder. **Expiry:** 30 days, pruned at start. **Re-entry:** appends. **Weight:** n/a. **Cascade:** `unregister` deletes the Updater's; the person's stay with their profile. **Race:** one file per process kind per day. |

## Order of work

```mermaid
flowchart TD
    W[Workspace, gate] --> T[dh-types, dh-text, dh-ports]
    T --> U[dh-update logic]
    T --> S[dh-store]
    T --> G[dh-guide Idle]
    U --> UT[dh-update-task]
    S --> UT
    T --> WS[dh-win-system]
    WS --> UT
    G --> A[dh-app, dh-panel]
    UT --> X[xtask cert, release]
    A --> X
    X --> CI[CI Windows job: install, update, refusal, rotation]
```

Caption: everything above `dh-win-system` builds and tests on Linux. **The first Windows task proves the cross-build and the hosted runner's desktop (D36, D37).**

## Exit criteria

Observed on the pilot PC unless noted:

- The installer, run by hand, shows SmartScreen once and UAC once, then the help button appears; it appears again after a restart.
- The help button, the app icon and the shortcut each bring up the panel, which shows `help_not_yet`.
- deskhelper reads the name of an elevated window, which proves `uiAccess` is active.
- With the PC on `pilot`, a newer release candidate installs itself within 24 h, or at the next sign-in, with no action from the person.
- CI shows a package signed by an unknown certificate refused, and nothing installed.
- CI shows a bridge release, then a switch release, leave only the new certificate in the Root store, with deskhelper still running under `uiAccess`.
- A PC on `group` ignores a release candidate.
- Uninstalling removes the program, the tasks, the Run entry, every `CN=deskhelper release` root and `%ProgramData%\deskhelper\`.

The shortcut is `Ctrl+Alt+A`, a proposal: the pilot check confirms it types nothing on the French keyboard.

## Delivery surface

- **Deployable units:** the deskhelper installer; the update feed; the first trust root.
- **Prerequisite resources:**
  - the public GitHub repository, created by you;
  - the first release certificate, made by `cargo xtask cert new` on the release machine;
  - on the release machine: `cargo-xwin`, `nsis`, `osslsigncode`, `gh`.
- **Enablement:** updates and the start at sign-in are on from install; the channel starts at `group`.
- **Activation order:** certificate, then repository, then a green CI, then `v0.1.0-rc.1` installed by hand on the pilot PC, then `rc.2` received by update, then a rotation, then `v0.1.0` installed by hand on group PCs. Each step is reversible except the rotation's switch release, after which the old key is no longer trusted.
- **Migration:** n/a, first release.
- **Manual ops:** each release and promotion is run by you, per `docs/release.md`; the first install on each PC is by hand, with the printed sheet.
- **First real exercise:** you install `v0.1.0-rc.1` on the pilot PC.
- **Validation:** T1 tests of `dh-update` for each rule above; T3 tests of install, update, refusal, rotation and uninstall with test certificates and a local feed.
- **Test tooling:** `FakeFeed`, `FakeTrust`, `MemoryTrust`, `FakePrograms`; on Windows, a local feed served by the T3 test and a test-only feed address behind the `test-feed` feature, absent from release builds.
- **Diagnosability:** the Updater's diagnostics name each release seen, the choice, the verdict with its reason, and the installer's exit code.
- **Runbook:** `docs/release.md`.
- **Rollback:** the Updater never installs a lower version; rolling back is releasing a higher version from the older commit. A switch release cannot be undone by update.
