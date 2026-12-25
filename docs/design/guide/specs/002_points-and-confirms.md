# M2 The guide points at each step of a written step list and confirms it

On the pilot PC, the box, the checks, the reveal hints and the log work on the test scenarios. The group sees no change: M2 ships only as release candidates.

Delivers F17, F18, F19, F20, F22, F23, F27, F28. The instruction of F17 is captioned in M2 and spoken from M3, when voice lands.

## Deliverables

### Core crates

- **`dh-types`:** `Element`, `ControlType`, `Filled`, `Rect`, `Point`, `Snapshot`, `Selector` with its matching rule, `Expectation`, `LearnedRoute`, `LearnedStep`, `LogEntry`, `LogEvent`.
- **`dh-ports`:** `ScreenReader` (`snapshot()`, `element_at(Point) -> Option<Hit>`, where `Hit` carries the element and its window title) and `BoxDrawer`, with `FakeScreen`, which plays snapshots on a timeline, and `RecordingBox`.
- **`dh-check`:**
  - `resolve(selector, snapshot)`: among the matches, an `automation_id` match narrows the set, then elements with area and not off screen; exactly one left is the target, several is `Ambiguous`;
  - `before_check(target, expected type, snapshot, hit)`: `Valid`, `Hidden(RevealHint)` or `Refused(reason)` per D14 and F20;
  - `typing_refusal(expectation, target)`: a typing step's target must be editable and not filled yet (D46);
  - reveal hints: `BringForward` when the step's window is not in front or the hit lands in another window, `Scroll` when the target is in the tree but off screen or without area, `OpenMenu` when it is missing and a menu button is visible, `Widen` when it is missing and the window is narrower than 1000 px;
  - `Watcher`: takes the before snapshot, refuses the step as not testable when the expectation holds within the 1.5 s settle window, confirms it when the expectation holds on two observations at least 300 ms apart, and times out after 60 s (D15); a typing step instead ends on its field's `filled` and `focused`, or asks whether the person has finished (D46);
  - `box_visible(target, hit)`: the box shows only while the target wins the hit-test (D20).
- **`dh-guide`:** the playback of a `LearnedRoute`:
  - the states `Idle`, `Guiding` and `AskingDidItWork`;
  - the events `RouteStarted`, `Observed`, `Button(Done | Repeat | Stuck | Yes | No)`;
  - the commands `Observe`, `ShowBox`, `HideBox`, `Say`, `Log`;
  - the typing step of D46: « Je vois que le champ … est rempli. », « Avez-vous fini de remplir le champ … ? », and the step confirmed by the person;
  - the rule of D19: 3 refused checks of one step, or 2 unconfirmed steps in a row, fail the route.
- **`dh-guide` runner:** executes the commands through `ScreenReader`, `BoxDrawer`, a caption sink, the session log and the `Clock`, and turns each result into an event.
- **`dh-store`:** `SessionLog`, which appends one JSON `LogEntry` per line to `log\YYYY-MM-DD.log` and prunes after 30 days.

### Windows crates

- **`dh-win-uia`:** `ScreenReader` on UI Automation, with values read only to compute `filled`, and `focused` from `HasKeyboardFocus`.
- **`dh-win-overlay`:** `BoxDrawer` on two click-through layered windows (D21).
- **`dh-app`:** the `dh-scenario` binary: `dh-scenario run <file>` plays a scenario on the real desktop; `dh-scenario --record <dir>` writes the snapshots it sees, for the T2 fixtures.

### Scenarios

- `scenarios/pay-bill.json`: the test page `spike/testpage/bill.html`.
- `scenarios/admin-setting.json`, `scenarios/install-program.json`, `scenarios/webmail-compose.json`: written from a `dh-scenario --record` of the pilot PC, since their names depend on the French Windows build.

## Exit criteria

- T1: every rule of `dh-check` and every transition of the playback has a test against fakes.
- T2: `pay-bill` replays to completion on recorded snapshots on Linux.
- On the pilot PC: each scenario plays to its end; the box sits on each target; it disappears while another window covers the target; `Est-ce que ça a marché ?` appears when you act outside the expected change; a typing step moves on once its field is filled and you leave it, and a password step asks whether you have finished.
- The session log holds the goal, each step's outcome and no field contents; files older than 30 days disappear at start.

## Delivery surface

- **Deployable units:** the deskhelper installer, as `v0.2.0-rc.N` on `pilot` only.
- **Prerequisite resources:** M1 installed on the pilot PC; the test page served from the repository.
- **Enablement:** `dh-scenario` is the only entry point; the help button still answers `help_not_yet`.
- **Activation order:** a release candidate reaches the pilot PC by update; no other unit moves.
- **Migration:** n/a, no stored file changes shape.
- **Manual ops:** you run each scenario on the pilot PC.
- **First real exercise:** `dh-scenario run scenarios/pay-bill.json` on the pilot PC.
- **Validation:** T1 and T2 above; T3 runs `dh-scenario` against `dh-testapp`.
- **Test tooling:** `FakeScreen`, `RecordingBox`, recorded fixtures in `fixtures/`.
- **Diagnosability:** every check verdict and watcher outcome is a diagnostic with the session id and step index.
- **Runbook:** n/a, a developer tool.
- **Rollback:** a later release candidate; the group never received M2.

## Persisted entities

| Entity | Questions |
|---|---|
| Session log day file | **Creation:** the Guide runner, sole writer (single instance, D16). **Expiry:** deleted 30 days after its date, at start and every 24 h. **Re-entry:** appends only; a repeated event is a second line. **Weight:** n/a. **Cascade:** none; uninstall leaves the person's folder. **Race:** one process, one runner thread. |
