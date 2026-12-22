# M3 The guide understands a spoken goal and guides it with the person's AI account

Spoken help on any goal, with redaction and the safety rules. Nothing is remembered between sessions: every route is planned by the model.

Delivers F02, F03, F06, F07, F08, F09, F10, F12, F13, F21, F24, F25, F26.

## Deliverables

### Core crates

- **`dh-types`:** `RouteProposal`, `Route`, `RoutePlan`, `PlanStep`, `InstallTarget`, `StepProposal`, `PictureHint`, `Profile`, `Helper`, `Verdict`, `ProviderConfig`, `ModelRoles`, `Config`, `Image`.
- **`dh-redact`:**
  - `black_out(snapshot, unmask) -> Vec<Rect>`: every element that accepts typing (`Edit`, `Document` that is editable, `is_password`), clipped to the window, or the whole window when `unreadable > 0` (D5, D31);
  - `mask(image, rects)`: paints the rectangles black on the window capture;
  - `unmask` is one rectangle, for one step, granted by the person (D31).
- **`dh-safety`:**
  - `rate_route`, `rate_plan`, `rate_step`: the danger rules of D10 from `rules.toml`, `check_goal` and `explain` for administrator steps (D25), install verification from the facts `FileTrust` and the winget digest give (D26), and the remote-access question (D27);
  - every verdict carries its `rule` and its `say` key; none blocks.
- **`dh-model`:**
  - the prompts in `prompts/`, one per request kind: `goal_question`, `routes`, `plan`, `step`;
  - `build_*` functions that wrap page text and element names in a delimited data block (D10);
  - `parse_*` functions that reject unknown fields, with one retry carrying the parse error;
  - `role_tests` (D18) and the provider presets, Blade always in the list (D8);
  - `HttpTransport`: the `ModelTransport` port on the OpenAI-compatible `chat/completions`, `audio/transcriptions` and `audio/speech` routes, through `ureq`.
- **`dh-guide`:** the full session machine of the architecture's state diagram: `AskingGoal` with at most 3 questions, `ConfirmingGoal`, `ChoosingRoute`, `Planning`, `Guiding` with model-proposed steps checked by the Step Checker and rated by the Safety Gate, `Warning`, `Done`; replans count as refusals (D19).
- **`dh-store`:** `config.json` and `profile.json` through the versioned store.
- **`dh-ports`:** `SpeechIn`, `SpeechOut`, `ModelTransport`, `KeyStore`, `ScreenCapture`, `InstallInspector`, with fakes; the foreground process's elevation arrives in `Snapshot.process_elevated`.
- **`dh-speech-provider`:** `SpeechIn` and `SpeechOut` on the provider's audio routes.

### Windows crates

- **`dh-win-speech`:** Windows French voice and recognition.
- **`dh-win-uia`:** `ScreenCapture`, and `process_elevated` in each snapshot.
- **`dh-win-system`:** `KeyStore` on Credential Manager, `InstallInspector`.
- **`dh-app`, `dh-panel`:** the setup screens (provider list, key, D32's sentence, profile questions), the conversation, the captions, the annotated picture of off-PC steps.

## Exit criteria

- T1: each danger rule, each administrator and install case, each redaction rule, each reply-parsing failure and each Guide transition has a test against fakes.
- T1: a whole session, from the help button to the goal, plays on `FakeScreen` with `ScriptedModel`, and every request the fake model received holds no field value and no unmasked editable area.
- On the pilot PC: the three reference tasks reach their goal with Windows speech and one provider.

## Delivery surface

- **Deployable units:** the deskhelper installer, `v0.3.0-rc.N` on `pilot`, then `v0.3.0` on `group`.
- **Prerequisite resources:** a key for one provider per PC, held by the person.
- **Enablement:** the first run after the update opens setup; provider speech stays off until switched on in settings (D9).
- **Activation order:** pilot release candidate, the reference tasks pass, then the final release from the same commit.
- **Migration:** n/a, `config.json` and `profile.json` are new.
- **Manual ops:** each person pastes their key at first run.
- **First real exercise:** you pay a bill on the test page by voice, on the pilot PC.
- **Validation:** T1 above; T3 checks Credential Manager and capture on the Windows runner.
- **Test tooling:** `ScriptedModel`, `FakeScreen`, `FakeCapture`, `MemoryKeys`, `ScriptedListener`, `RecordingSpeech`.
- **Diagnosability:** each model request's kind, duration, parse outcome and the provider id; never its content.
- **Runbook:** `docs/release.md`, unchanged.
- **Rollback:** a later release; the new files are ignored by older versions per D38.

## Persisted entities

| Entity | Questions |
|---|---|
| `config.json` | **Creation:** setup and settings, through the Guide runner, sole writer. **Expiry:** n/a, kept until uninstall of the person's folder. **Re-entry:** setup rewrites the whole file. **Weight:** n/a. **Cascade:** removing a provider deletes its key from Credential Manager. **Race:** one process (D16). |
| `profile.json` | **Creation:** setup's profile questions, sole writer the Guide runner. **Expiry:** n/a. **Re-entry:** rewritten whole. **Weight:** n/a. **Cascade:** a removed helper stops being suggested at once. **Race:** one process. |
| Provider keys | **Creation:** setup, in Credential Manager (D17). **Expiry:** deleted with their provider. **Re-entry:** `set` replaces. **Weight:** n/a. **Cascade:** none. **Race:** one process. |
