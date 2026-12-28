# Architecture

deskhelper is one Windows program that watches the screen, points at what to do, speaks, and checks what happened, while the person performs every action. A model chosen by the person proposes routes and steps; local components verify every proposal against the live screen and against fixed safety rules before anything is shown.

## Boundary

deskhelper owns everything between the screen and the person:

- **Owns:**
  - reading the screen through Windows UI Automation and screenshots;
  - drawing the target box and the panel;
  - speech in and out;
  - checking each step before and after;
  - the profile, the learned routes and the session log, all on the PC.
- **Supplied to it:**
  - the model, by an OpenAI-compatible provider the person holds a key for;
  - the voices and speech recognition of Windows 11, through the default speech implementation;
  - the update feed, from the GitHub Releases of the deskhelper repository (D28).
- **Out of scope:**
  - acting on the machine: no clicks, typing, scrolling or window moves;
  - contacting anyone;
  - any server of our own.

```mermaid
flowchart LR
    person([Person])
    subgraph pc[The person's PC]
        subgraph dh[deskhelper process]
            Panel
            Overlay
            Guide
            Observer
            Redactor
            StepChecker[Step Checker]
            SafetyGate[Safety Gate]
            ModelGateway[Model Gateway]
            Speech
            Stores[Stores]
        end
        subgraph ut[SYSTEM update task]
            Updater
        end
        apps[Windows and apps]
        winspeech[Windows speech]
        credman[Credential Manager]
    end
    provider[(Model provider)]
    feed[(Update feed)]
    person <--> Panel
    person -- acts on --> apps
    Overlay -. box over .-> apps
    Observer -- reads --> apps
    Speech <--> winspeech
    ModelGateway --> provider
    ModelGateway --> credman
    Updater --> feed
    Updater -- installs and reopens --> dh
```

Caption: deskhelper reads the apps and draws over them; only the person acts on them. **The only arrow from deskhelper into an app is a read.**

## Components

### Panel

The window the person talks to: help button, captions, conversation, setup screens. Drawn by Tauri in look B (distinct, large and warm).

- **In:**
  - the always-visible help button and the shortcut (F05);
  - every caption of every spoken sentence (F06);
  - buttons "C'est fait", "Répéter", "Je suis bloqué", "Parler";
  - the scripted setup screens (F02, F03);
  - export and import of learned routes (F16).
- **Out:**
  - deciding what to say: it renders what the Guide sends;
  - the target box, which the Overlay draws.

### Overlay

The click-through box drawn around the target and its short label, as two native layered windows (spike `spike/feasibility.py`, class `Overlay`).

- **In:**
  - placing, moving and hiding the box at screen coordinates in physical pixels;
  - per-monitor DPI awareness;
  - staying above windows that run as administrator, which `uiAccess` allows (D22).
- **Out:**
  - deciding whether the target is visible: it obeys `show` and `hide` from the Step Checker.

### Observer

The only component that reads other programs.

- **In:**
  - snapshots of the foreground window's UI Automation tree as `Element` records (Contracts);
  - hit-testing a point;
  - the Windows build number;
  - excluding deskhelper's own windows by process id;
  - reading windows that run as administrator, which `uiAccess` allows (D22).
- **Out:**
  - passing on field values: it reads a value only to compute `filled`, and drops it at once (D6, D29, F25);
  - judging whether a target is right, which belongs to the Step Checker.

### Redactor

Produces the screenshot that may leave the PC.

- **In:**
  - capturing the foreground window;
  - blacking out the rectangle of every editable element, rich-text editors included, and every element flagged `IsPassword` (F24, D31);
  - leaving one area unblacked for one step when the person allowed it (D31);
  - an allow-list of exceptions, empty by default, each added as its own decision.
- **Out:**
  - choosing whether a screenshot is sent: the Model Gateway decides from the provider's capability.

### Step Checker

Turns a proposed step into a checked one, and confirms its outcome.

- **In:**
  - before-checks (F19): the target exists, has on-screen area, has the expected control type, is enabled, and wins the hit-test at its centre;
  - choosing the reveal hint when a check fails (F20): bring the window forward, scroll, open ☰, widen the window;
  - after-checks (F22): the settle window, then the before/after difference, or a typing step's field (D46);
  - the "did it work?" fallback after the wait limit (F23);
  - telling the Overlay to show or hide while the person works.
- **Out:**
  - proposing steps, which belongs to the Guide and the model;
  - safety judgement, which belongs to the Safety Gate.

### Safety Gate

Local rules the model cannot override (D10).

- **In:**
  - rating each proposed route, plan and step against the danger rules;
  - a `warn` verdict for a danger rule, spoken by the Guide, that names the risk and suggests checking with a helper (D10);
  - an `explain` verdict for administrator steps the confirmed plan announced, and a `check_goal` verdict for unexpected ones (D25);
  - verifying a program about to be installed, with an `explain` verdict when verified and a `warn` verdict when not (D26);
  - never blocking: every verdict leaves the decision to the person (D10).
  - detecting those steps: the target window's process runs elevated, or the model tagged the step `needs_admin`.
- **Out:**
  - asking the model whether something is safe: the rules are fixed code and data shipped with the program.

### Guide

The session: the only component that sequences the others.

- **In:**
  - the goal questions, at most 3 (F07), and the restatement before guiding (F09);
  - choosing a route (F10–F14) and switching routes after repeated failure;
  - the hybrid step loop (D4);
  - off-PC steps with their annotated picture (F21);
  - writing every log entry (F27) and resuming (F29).
- **Out:**
  - reading the screen, which the Observer does;
  - talking to the provider, which the Model Gateway does;
  - storage, which the Stores do.

### Model Gateway

The one door to the model (F26).

- **In:**
  - the provider list, the active provider and its key;
  - building each request, with page text wrapped as data (D10);
  - parsing replies into `RouteProposal`, `RoutePlan` and `StepProposal`, refusing malformed ones;
  - the model assigned to each role of the active provider, and what each was tested to accept (D23, D18).
- **Out:**
  - retries across providers: one provider is active, the others are spares the person switches to (D8).

### Speech

Speaking and listening in French behind one interface (D9).

- **In:**
  - `speak(text)`, `listen() -> transcript`;
  - the default implementation on Windows 11's own French voice and recognizer;
  - a provider implementation on the active provider's transcription and speech models, selectable in settings (D9).
- **Out:**
  - the caption, which the Panel shows from the same text.

### Stores

Files on the PC, each with one writer.

- **In:**
  - `Profile` (F03): devices, helpers, preferences;
  - `RouteStore` (F14–F16): learned routes and their scores, export and import;
  - `SessionLog` (F27–F29): text log, 30-day pruning;
  - `Config`: provider list without keys.
- **Out:**
  - keys, which live in Windows Credential Manager (D17).

### Updater

Keeps the program current with no action from the person (F04). It is `dh-update-task`, started by scheduled tasks running as SYSTEM, outside the deskhelper process (D41).

- **In:**
  - reading the feed when Windows starts, at each sign-in and every 24 h, on the PC's channel, `pilot` or `group` (D28, D43);
  - downloading into a folder only SYSTEM can write, and checking the package's signature against the trusted certificate list before anything is applied;
  - installing the package silently once deskhelper has closed itself for it, then reopening deskhelper (D42);
  - keeping the PC's trusted roots equal to the installed trust list (D30).
- **Out:**
  - deciding when deskhelper may close: deskhelper closes itself only when no session is running;
  - signing, which the release machine does (D11).

## Contracts

The data that crosses between components. Required fields are refusal conditions: a record missing one is rejected where it arrives.

### Element

Published by the Observer.

| Field | Shape | Meaning |
|---|---|---|
| `ref` | u32, required | Index in this snapshot. Valid only for the snapshot it came from. |
| `name` | string | UI Automation name, the label the person sees. |
| `control_type` | enum, required | UI Automation control type, e.g. `Button`, `Edit`, `ListItem`. |
| `automation_id` | string | Developer id, when the app sets one. Unstable on rebuilt fields. |
| `rect` | [i32; 4], required | Screen rectangle in physical pixels. `[0,0,0,0]` means no area. |
| `enabled` | bool, required | |
| `offscreen` | bool, required | UI Automation's own flag. |
| `is_password` | bool, required | `IsPassword` property. |
| `editable` | bool | Accepts typing: an `Edit`, or an element whose Value or Text pattern is not read-only, such as a rich-text editor (D31). |
| `filled` | `true` \| `false` \| `unknown`, required | Whether the field holds text, for editable elements (D29). Never the text. |
| `focused` | bool | Holds the keyboard focus: UI Automation's `HasKeyboardFocus` (D46). |
| `parent` | u32 | `ref` of the parent element. |

### Snapshot

Published by the Observer.

| Field | Shape | Meaning |
|---|---|---|
| `taken_at` | timestamp, required | |
| `windows_build` | u32, required | E.g. 26300. |
| `window_title` | string, required | Foreground window title. |
| `process_name` | string, required | E.g. `msedge.exe`. |
| `process_elevated` | bool | The window's process runs as administrator (D25). |
| `elements` | [Element], required | Depth-first, capped at 40 levels. |
| `unreadable` | u32, required | Elements the walk could not read. Above zero, the Redactor blacks out the whole window. |

### StepProposal

Returned by the model through the Model Gateway.

| Field | Shape | Meaning |
|---|---|---|
| `kind` | `on_pc` \| `off_pc` \| `reveal` \| `replan`, required | `replan`: the screen no longer fits the plan, no other field is read. |
| `say` | string, required | The French sentence spoken and captioned. |
| `target_ref` | u32, required for `on_pc` | An `Element.ref` of the snapshot sent with the request. |
| `target_type` | control type, required for `on_pc` | Must equal the element's `control_type`. |
| `expect` | Expectation, required for `on_pc` | What should differ after the action. |
| `picture` | `PictureHint`, for `off_pc` | What to draw on the annotated picture. |
| `tags` | [string] | The model's own risk tags. A tag can only add a check, such as `needs_admin` (D25), never remove one. |

### Expectation

| Field | Shape | Meaning |
|---|---|---|
| `appears` | [Selector] | Elements that must exist after and did not exist before. |
| `disappears` | [Selector] | Elements that must have gone. |
| `window_changes` | bool | Foreground window title or process must change. |
| `target_filled` | bool | The step's target, an editable field, will hold text (D46). |

At least one field must be non-empty. `target_filled` is the only field when set.

### Selector

The stable description of an element, used in expectations and learned routes.

| Field | Shape | Meaning |
|---|---|---|
| `control_type` | control type, required | |
| `name` | string | Exact name. |
| `name_pattern` | string | Case-insensitive regular expression, matched anywhere. |
| `automation_id` | string | Hint only, never sufficient alone. |
| `window_pattern` | string, required | Pattern on the window title. |

`name` or `name_pattern` is required.

### RouteProposal

| Field | Shape | Meaning |
|---|---|---|
| `goal_kind` | string, required | Normalised goal, e.g. `pay_bill`, `change_email`, `print_document`. |
| `routes` | [Route], required | Ranked, best first. |

### Route

| Field | Shape | Meaning |
|---|---|---|
| `id` | string, required | Stable key, e.g. `pay_bill/web/provider-site`. |
| `summary` | string, required | One French sentence the person hears. |
| `stays_on_pc` | bool, required | Routes that stay on the PC rank first (F10). |
| `needs` | [string] | Profile resources it needs, e.g. `smartphone`, a helper's label. |

### RoutePlan

Returned by the model through the Model Gateway when no validated route exists (D4).

| Field | Shape | Meaning |
|---|---|---|
| `route_id` | string, required | `Route.id` of the chosen route. |
| `steps` | [PlanStep], required | Ordered, at least one. |

`PlanStep` holds `intent` (string, required: what the step achieves, e.g. "ouvrir la page de paiement"), `kind` (`on_pc` \| `off_pc`, required), `where` (string: the app or site the step happens in), `needs_admin` (bool, required: Windows will ask for administrator permission, D25), `reads` (optional: the area the step needs to see unblacked, D31) and `install` (optional: the program's `name` and expected `publisher`, D26). A plan step names no target; the target comes from the `StepProposal` against the live screen.

### LearnedRoute

Written by the RouteStore. Never holds personal data (F15).

| Field | Shape | Meaning |
|---|---|---|
| `route_id` | string, required | `Route.id`. |
| `goal_kind` | string, required | |
| `app_key` | string, required | Process name plus site host, e.g. `msedge.exe:www.example-water.fr`. |
| `steps` | [LearnedStep], required | |
| `successes`, `failures` | u32, required | Ranking inputs (F14). |
| `last_failure_at` | date | A failure lowers the rank, it never excludes the route. |

Ranking: score `(successes + 1) / (successes + failures + 2)`, then fewer failures, then `route_id`. Routes are keyed by `goal_kind` and `route_id`.

`LearnedStep` holds `kind`, `say`, a `Selector` for the target, an `Expectation` and, optionally, the `PlanStep` it came from. It holds no field value, amount, name of a person or account number. Its selector's `window_pattern` keeps only the window title's first segment, before " - ", with digit runs generalised: the rest of a title often names the account or the document.

### LogEntry

One line of the session log.

| Field | Shape | Meaning |
|---|---|---|
| `at` | timestamp, required | |
| `session` | string, required | Session id. |
| `event` | enum, required | `goal`, `route_chosen`, `step_shown`, `step_done`, `step_unconfirmed`, `route_failed`, `admin_confirmed`, `safety_warning`, `warning_overridden`, `session_end`. |
| `text` | string, required | The sentence spoken, or the goal restated. Never a field value. |
| `route_id` | string | |
| `goal_kind` | string | On `goal` entries, so an interrupted session can resume (F29). |

`route_chosen` entries say `learned` or `proposed`.

### Profile

Written by the Stores from the setup conversation (F03). Holds resources the guide may suggest, never credentials.

| Field | Shape | Meaning |
|---|---|---|
| `devices` | [string], required | E.g. `smartphone`, `printer`, `scanner`. |
| `helpers` | [Helper], required | Possibly empty. |
| `text_size` | `large` \| `larger`, required | Panel text size. |
| `provider_speech` | bool, required | Speech through the provider (D9). False by default. |

`Helper` holds `label` (string, required: how the person names them, e.g. "Marie"), `relation` (string: e.g. "ma fille") and `email` (string: where the helper summary is addressed, D45). No phone number or postal address.

### Verdict

Returned by the Safety Gate for a route, a plan or a step.

| Field | Shape | Meaning |
|---|---|---|
| `kind` | `pass` \| `explain` \| `check_goal` \| `warn`, required | `warn` and `check_goal` wait for the person's answer before the step is shown. |
| `rule` | string | The rule that matched, e.g. `gift_card`, `needs_admin`, `unverified_install`. |
| `say` | `TextKey`, required unless `pass` | The fixed French sentence from `dh-text`. |

### ProviderConfig

| Field | Shape | Meaning |
|---|---|---|
| `id` | string, required | E.g. `blade`. |
| `label` | string, required | Shown in setup. |
| `base_url` | URL, required | E.g. `https://api.models.blade.sh/v1`. |
| `models` | ModelRoles, required | The model used for each role (D23). |
| `active` | bool, required | Exactly one provider is active. |

### ModelRoles

| Field | Shape | Meaning |
|---|---|---|
| `text` | string, required | Goal questions and route choice. |
| `vision` | string | Step proposals with a screenshot. Unset: element list only (D7). |
| `transcribe` | string | Provider speech-to-text. Unset: Windows recognizer. |
| `speak` | string | Provider text-to-speech. Unset: Windows voice. |

Each set role carries `tested_ok` (bool, required), written by the setup test (D18). A role is used only when `tested_ok` is true.

### ReleaseManifest

The `release.json` asset of every release in the feed. It guides the Updater's choice; the installer's own signature is what it trusts.

| Field | Shape | Meaning |
|---|---|---|
| `schema_version` | int, required | 1. |
| `version` | semver, required | E.g. `1.3.0-rc.2`. Equals the release's tag without its `v`. |
| `installer` | string, required | The installer asset's file name. |
| `sha256` | hex string, required | The installer's digest. |
| `bridge` | bool, required | True for a bridge release (D30), which no PC skips. |

## Software design

The code is split so that everything except talking to Windows builds and tests on Linux. A human reading it finds one crate per component, the same file layout in every crate, and one place where the parts are wired together.

### Principles

- **Platform-free core, Windows behind ports (D33).**
  - Core crates hold all decisions and run anywhere.
  - Each Windows capability is a trait in `dh-ports`, implemented in a `dh-win-*` crate.
- **The Guide is a state machine with no I/O (D34).**
  - `Guide::handle(event) -> Vec<Command>` decides.
  - A runner executes the commands through the ports and feeds the results back as events.
- **No async in the core (D34).** Threads and channels only, with blocking HTTP calls.
- **One composition root.** `dh-app/src/wiring.rs` is the only file that names concrete adapters.

### Repository layout

```
deskhelper/
├── Cargo.toml                  workspace, one version for every crate
├── rust-toolchain.toml         pinned stable toolchain, msvc and wasm targets
├── README.md                   purpose, crate map, gate commands
├── CONTRIBUTING.md             conventions, test tiers, release steps
├── crates/
│   ├── dh-types/               contracts (serde), also compiled to wasm
│   ├── dh-text/                French text catalogue (fr.toml)
│   ├── dh-ports/               traits for every outside capability
│   ├── dh-guide/               session state machine and its runner
│   ├── dh-check/               Step Checker
│   ├── dh-redact/              black-out rectangles and image masking
│   ├── dh-safety/              danger rules, verdicts, install verification
│   ├── dh-model/               Model Gateway: prompts, HTTP client, parsing
│   ├── dh-store/               profile, routes, config, session log
│   ├── dh-update/              Updater logic: release choice, bridge rule, package verdict, trust sync
│   ├── dh-speech-provider/     provider speech through the ModelTransport port
│   ├── dh-try/                 terminal session on recorded pages, for Linux
│   ├── dh-win-uia/             ScreenReader and ScreenCapture on UI Automation
│   ├── dh-win-overlay/         BoxDrawer on layered windows
│   ├── dh-win-speech/          SpeechIn and SpeechOut on Windows speech
│   ├── dh-win-system/          KeyStore, FileTrust, process elevation, trust store
│   ├── dh-panel/               Leptos front end, built to wasm
│   ├── dh-app/                 Tauri shell, wiring, the deskhelper and dh-scenario binaries
│   ├── dh-update-task/         the Updater binary the SYSTEM tasks run, and the installer's setup hooks
│   └── dh-testapp/             a small Win32 window with known controls, for Windows tests
├── scenarios/                  M2 test scenarios, LearnedRoute files, and dh-try's recorded pages
├── fixtures/                   recorded Snapshot files, for Linux tests
└── xtask/                      build, package, sign and release commands
```

### Crates

Arrows are compile-time dependencies.

```mermaid
flowchart TD
    app[dh-app]
    panel[dh-panel]
    guide[dh-guide]
    check[dh-check]
    redact[dh-redact]
    safety[dh-safety]
    model[dh-model]
    store[dh-store]
    sprov[dh-speech-provider]
    try[dh-try]
    ports[dh-ports]
    types[dh-types]
    text[dh-text]
    wuia[dh-win-uia]
    wov[dh-win-overlay]
    wsp[dh-win-speech]
    wsys[dh-win-system]
    utask[dh-update-task]
    upd[dh-update]
    app --> guide
    app --> wuia
    app --> wov
    app --> wsp
    app --> wsys
    app --> sprov
    guide --> check
    guide --> redact
    guide --> safety
    guide --> model
    guide --> store
    guide --> text
    check --> ports
    redact --> types
    safety --> types
    safety --> text
    model --> ports
    sprov --> ports
    try --> guide
    try --> sprov
    wuia --> ports
    wov --> ports
    wsp --> ports
    wsys --> ports
    utask --> wsys
    utask --> upd
    upd --> ports
    ports --> types
    store --> types
    panel --> types
    panel --> text
```

Caption: adapters depend only on `dh-ports`, never on the core crates. **Replacing a Windows adapter with a fake touches nothing but the wiring.**

| Crate | Kind | Owns | Builds on |
|---|---|---|---|
| `dh-types` | core | Every contract, with serde and validation. | any, wasm included |
| `dh-text` | core | Every fixed French sentence, by key. Model sentences are not in it. | any, wasm included |
| `dh-ports` | core | The traits below and their test fakes (feature `fakes`). | any |
| `dh-guide` | core | Session states, events, commands, the runner thread. | any |
| `dh-check` | core | Before-checks, settle window, before/after difference, reveal hints. | any |
| `dh-redact` | core | Which rectangles to black out, and masking an image. | any |
| `dh-safety` | core | Danger rules from `rules.toml`, verdicts, install verification logic. | any |
| `dh-model` | core | Prompts, requests, reply parsing, role tests, provider presets. | any |
| `dh-store` | core | Files under `%LOCALAPPDATA%\deskhelper\`, pruning, export and import. | any |
| `dh-update` | core | Choosing the release to install, the bridge rule, the package verdict, the trust-root sync plan. | any |
| `dh-speech-provider` | adapter | `SpeechIn` and `SpeechOut` on the provider's audio routes, microphone through `cpal`. | any |
| `dh-try` | binary | A terminal session: the shipped Guide, Model Gateway, stores and provider speech, with recorded pages for the screen and the terminal for the box and the panel. | any |
| `dh-win-uia` | adapter | `ScreenReader`, `ScreenCapture`. | Windows |
| `dh-win-overlay` | adapter | `BoxDrawer`. | Windows |
| `dh-win-speech` | adapter | `SpeechIn`, `SpeechOut`. | Windows |
| `dh-win-system` | adapter | `KeyStore`, `FileTrust`, `InstallInspector`, `TrustStore`, `ProgramControl`, and the setup hooks' calls: scheduled tasks, folder permissions, the sign-in Run entry. | Windows |
| `dh-panel` | front end | The panel screens. | wasm |
| `dh-app` | shell | Tauri setup, wiring, Tauri commands and events, single instance, closing for a ready update. | Windows |
| `dh-update-task` | binary | The Updater: wiring `dh-update` to Windows, and the `register` and `unregister` hooks the installer runs. | Windows |
| `dh-testapp` | binary | A test window for Windows integration tests. | Windows |

Every crate has the same layout:

- `src/lib.rs` opens with a doc comment of at most 3 lines: the component it implements and what it does not do;
- `src/error.rs` holds its `Error` enum;
- `tests/` holds its functional tests, against fakes.

### Ports

Every capability outside the core. Each method returns `Result<T, PortError>`.

| Trait | Methods | Adapters | Fake |
|---|---|---|---|
| `ScreenReader` | `snapshot() -> Snapshot`, `element_at(Point) -> Option<Element>`, `find(&Selector) -> Option<Element>`, `windows_build() -> u32` | `dh-win-uia` | `FakeScreen`: replays `Snapshot` files, scripted changes over time |
| `ScreenCapture` | `capture_foreground() -> Image` | `dh-win-uia` | `FakeCapture`: fixed image |
| `InstallInspector` | `inspect(&InstallTarget) -> InstallFacts` | `dh-win-system` (winget, WinVerifyTrust) | `FakeInstalls`: fixed facts |
| `BoxDrawer` | `show(Rect, &str)`, `hide()` | `dh-win-overlay` | `RecordingBox`: records calls |
| `Captions` | `show(&str)`, `picture(&PictureHint)` | `dh-app` (the panel) | `RecordingCaptions` |
| `SpeechOut` | `speak(&str)`, `stop()` | `dh-win-speech`, `dh-speech-provider` | `RecordingSpeech` |
| `SpeechIn` | `listen(Duration) -> Option<String>` | `dh-win-speech`, `dh-speech-provider` | `ScriptedListener`: returns queued answers |
| `ModelTransport` | `chat(&ChatRequest) -> ChatReply`, `transcribe(&Audio) -> String`, `speech(&str) -> Audio` | `dh-model` (HTTP through `ureq`) | `ScriptedModel`: replies keyed by request kind |
| `KeyStore` | `get(provider) -> Option<Secret>`, `set(provider, Secret)`, `delete(provider)` | `dh-win-system` (Credential Manager) | `MemoryKeys` |
| `FileTrust` | `signer(&Path) -> Option<Signer>`, `sha256(&Path) -> Digest` | `dh-win-system` (WinVerifyTrust) | `FakeTrust` |
| `TrustStore` | `add_root(&Cert)`, `remove_root(&Thumbprint)`, `roots() -> Vec<Thumbprint>` | `dh-win-system` | `MemoryTrust` |
| `Clock` | `now() -> Instant`, `today() -> Date` | `dh-ports` (system clock) | `ManualClock` |
| `UpdateFeed` | `releases() -> Vec<FeedRelease>`, `download(&Asset, &Path)` | `dh-update` (GitHub Releases API through `ureq`) | `FakeFeed`: releases and files from a folder |
| `MailDraft` | `open(&Draft) -> Opened \| NoMailProgram`, where `Draft` holds the recipient, subject, body and one attachment | `dh-win-system` (Simple MAPI `MAPISendMailW` with `MAPI_DIALOG`, which shows the compose window and sends nothing) | `RecordingDrafts` |
| `ProgramControl` | `running_sessions() -> Vec<SessionId>`, `run_installer(&Path) -> i32`, `open_in(SessionId)` | `dh-win-system` | `FakePrograms` |

`Secret` never implements `Debug` or `Display`, so a key cannot reach a log by accident.

### Guide state machine

The Guide owns the session. Its states:

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> AskingGoal: help pressed
    Idle --> OfferingResume: help pressed, unfinished session in log
    OfferingResume --> Guiding: resume accepted
    OfferingResume --> AskingGoal: resume declined
    AskingGoal --> ConfirmingGoal: goal found or 3 questions asked
    ConfirmingGoal --> AskingGoal: person says no
    ConfirmingGoal --> ChoosingRoute: person says yes
    ChoosingRoute --> Planning: no validated route
    ChoosingRoute --> Guiding: validated route
    Planning --> Guiding: plan accepted
    Guiding --> Warning: Safety Gate warn or check_goal
    Warning --> Guiding: person goes on
    Warning --> ChoosingRoute: person stops
    Guiding --> Planning: replan
    Guiding --> ChoosingRoute: route failed
    Guiding --> Done: goal reached
    Done --> Idle: thanks pressed
    ChoosingRoute --> Blocked: no route left
    Planning --> Blocked: model unreachable
    Blocked --> Guiding: retry, back where it stopped
    Blocked --> Idle: abandon
    Blocked --> HelperSummary: ask a helper
```

Caption: one session from the help button to the goal. **Every exit from Guiding passes through a state the person can see.**

Closing the panel returns any state to Idle and leaves the session resumable, except `Done`, which it ends as finished; silence never leaves a state (D44, D45). `Blocked` is reached from every state that asks the model when the model cannot be reached (D45).

`Guide::handle` takes one `Event` and returns `Command`s:

- **Events:**
  - from the person: `HelpPressed`, `Heard(String)`, `Button(Done | Repeat | Stuck | Thanks | Retry | Abandon | AskHelper)`, `PanelClosed`;
  - from the runner: `SnapshotTaken`, `ModelReplied`, `Checked`, `StepSeen`, `StepTimedOut`, `PortFailed`, `MicLost`.
- **Commands:**
  - to the person: `Say(TextKey | String)`, `ShowBox(Rect, label)`, `HideBox`, `ShowPicture`;
  - to the runner: `TakeSnapshot`, `AskModel(request)`, `CheckBefore(proposal)`, `WatchAfter(expectation)`, `Listen`;
  - to the Stores: `Log(LogEntry)`, `SaveRoute(LearnedRoute)`, `RecordFailure(route_id)`.

The runner thread owns the ports, executes commands in order, and turns each result into an event. A test drives `Guide::handle` directly with events and asserts the commands, with no thread and no port.

### Threads and channels

| Thread | Owns | Receives |
|---|---|---|
| Tauri main | the web view, Tauri commands | events for the panel |
| Guide runner | the `Guide`, the core ports | `Event` channel |
| UI Automation | COM initialised as multithreaded, every UI Automation call | requests from `dh-win-uia`'s port handle |
| Overlay | the two layered windows and their message loop | show and hide requests |
| Speech | the Windows speech objects | speak and listen requests |

- The Guide runner is the only writer of the Stores.
- A port handle is a cheap `Send` struct that sends requests to its adapter's thread and waits for the reply, with a timeout from the request.
- Model calls block the Guide runner. The person sees "Je réfléchis…" through a `Say` sent before the call.

### Errors

- Each crate has one `Error` enum built with `thiserror`. The app maps them to `anyhow` only at the top level.
- `PortError` carries the port's name and whether a retry may help.
- `unwrap` and `expect` are denied outside tests by clippy (`unwrap_used`, `expect_used`).
- A port failure becomes a `PortFailed` event. The Guide answers with a sentence for the person and a log entry, never a crash.

### Diagnostics

- Developer diagnostics go through `tracing`, to `%LOCALAPPDATA%\deskhelper\diag\YYYY-MM-DD.log`, pruned after 30 days like the session log.
- Every span carries the session id and the step index, the same ids the session log uses.
- Diagnostics hold no field value, no screenshot, no key and no transcript of what the person said.

### Persistence

- Every file is JSON with a top-level `schema_version`.
- A write goes to a temporary file in the same folder, then replaces the target, so a crash never leaves half a file.
- A file with a newer `schema_version` than the program knows is left untouched and read as absent, with a diagnostic.

The program lives in Program Files (D22). Per-user data lives under `%LOCALAPPDATA%\deskhelper\`:

- `config.json`: `ProviderConfig` list, no keys;
- `profile.json`: `Profile`;
- `routes.json`: `LearnedRoute` list;
- `log\YYYY-MM-DD.log`: one `LogEntry` per line, one file per day;
- `diag\YYYY-MM-DD.log`: developer diagnostics.

Machine-wide files live under `%ProgramData%\deskhelper\`, written by the Updater unless noted:

- `shared\channel.json`: `pilot` or `group`, written by the panel's hidden setting (D43); `shared\` is the one folder every account may change, and the Updater only reads from it;
- `updates\`: the downloaded installer, readable and writable by SYSTEM only;
- `update-ready.json`: the version waiting to be installed, readable by every account;
- `dh-update-task-apply.exe`: the copy of the Updater that `apply` runs from, so the installer can replace the original;
- `diag\YYYY-MM-DD.log`: the Updater's diagnostics.

The trusted certificate list, `trust.json`, is compiled into `dh-update-task`.

### Model requests

- Prompts are Markdown files in `crates/dh-model/prompts/`, one per request kind, included at compile time.
- Each prompt ends with the JSON shape the reply must have. Replies are parsed into `dh-types` structs that reject unknown fields.
- A malformed reply gets one retry with the parse error added to the request. A second malformed reply counts as a refused proposal (D19).
- Page text and element names go inside a delimited data block (D10).

### Front end

- `dh-panel` is a Leptos app rendered in the browser, built to wasm by Trunk, served by Tauri.
- It reads `dh-types` for every message and `dh-text` for every fixed sentence.
- It calls Tauri commands: `press_help`, `press_button`, `submit_text`, `setup_select_provider`, `setup_set_key`, `export_routes`, `import_routes`, and `about` and `set_channel` for the about screen (D43).
- It listens to Tauri events: `caption`, `state`, `step`, `picture`, `setup_screen`.
- It holds no session logic. Everything it shows comes from an event.

### Tests

Four tiers, each run where it can run:

| Tier | What | Runs on | Who runs it |
|---|---|---|---|
| T1 unit and functional | Core crates against the fakes of `dh-ports`. | Linux, CI Linux job | Claude, every change |
| T2 recorded screens | `FakeScreen` replaying `fixtures/` snapshots recorded on Windows by `dh-scenario --record`. | Linux, CI Linux job | Claude, every change |
| T3 Windows integration | Adapters against `dh-testapp`: element finding, hit-test, capture, box placement, signature checks, install and uninstall with a test certificate. | CI Windows job | Claude, every push |
| T4 scenarios | `scenarios/` run by `dh-scenario` on the real desktop, then the reference tasks. | The pilot PC | You, per milestone |

- Expectations come from committed fixtures, never from the code under test.
- A T3 test that needs an interactive desktop checks for one first and fails with a clear message if it is missing (D36).

### Build and gate

- The toolchain is pinned in `rust-toolchain.toml`, with the `x86_64-pc-windows-msvc` and `wasm32-unknown-unknown` targets.
- On Linux, Windows crates are linted with `cargo xwin clippy --target x86_64-pc-windows-msvc`.
- The gate, run before every commit, is `cargo xtask gate`. It runs:
  - `cargo fmt --check`;
  - `cargo clippy --workspace --all-targets -- -D warnings`;
  - `cargo test --workspace` on the core crates;
  - the Windows check above;
  - the panel's wasm build.
- CI repeats the gate and adds the T3 job on a GitHub-hosted Windows runner.
- `cargo xtask release <version>` builds, signs with the release key on the release machine, and drafts the GitHub release (D37).

## Mechanisms

### Hybrid step loop

#### D4 — A validated route runs first; otherwise the model plans the whole route, then proposes each step from the plan and the live screen; the PC verifies every step either way

Status: taken.

A validated route is a `LearnedRoute`: a plan that has reached the goal at least once. When the RouteStore holds one for the goal and app, the Guide replays its steps. When none exists, the Guide first asks the model for a `RoutePlan`: the ordered step intents for the chosen route, with no targets. For each plan step, the Guide sends the model the plan, the current step and the current snapshot, and gets one `StepProposal` with a concrete target. When the screen no longer fits the plan, the model answers `replan` and the Guide asks for a new plan from the current screen. A learned step with no match on screen falls back to a proposed step for that plan step. Every step, learned or proposed, passes the Step Checker and the Safety Gate before the box is drawn. When the route reaches the goal, the plan and the selectors of its confirmed steps become a `LearnedRoute`.

- **Why:**
  - Learned routes are fast and need no model call.
  - A plan gives every step proposal its intent and gives the person a step count ("Étape 2 sur 5").
  - Targets are chosen against the live screen, so a page that differs from what the model expected costs a replan, never a wrong box.
  - Checking every step locally means a model mistake shows up as a refused step, never as a wrong box.
- **Rejected:**
  - Replaying the plan's targets as written: brittle when a page differs from what the model expected.
  - Step by step with no plan: each proposal guesses the route again, and the person gets no step count.
  - Learned routes only: no help for a new task.
- **Cost accepted:** two code paths produce steps, and both must feed the same checks.

```mermaid
flowchart TD
    route([Route chosen]) --> validated{Validated route<br/>exists?}
    validated -- no --> plan[Model plans the route]
    plan --> start
    validated -- yes --> start
    start([Next plan step]) --> learned{Learned step<br/>matches screen?}
    learned -- yes --> checks
    learned -- no --> ask[Model proposes a step<br/>for this plan step]
    ask -- replan --> plan
    ask --> checks{Step Checker<br/>before-checks}
    checks -- hidden --> reveal[Reveal hint step]
    reveal --> start
    checks -- refused --> retry{Fewer than 3<br/>refusals for this step?}
    retry -- yes --> ask
    retry -- no --> switch[Route failed]
    checks -- pass --> gate{Safety Gate}
    gate -- warn --> warn[Warn and ask]
    warn -- person goes on --> show
    warn -- person stops --> switch
    gate -- pass --> show[Box and voice]
```

Caption: from a chosen route to each box. **A step reaches the person only through both the Step Checker and the Safety Gate, and a warned step only once the person chooses to go on.**

#### D19 — A route fails after 3 refused proposals for one step or 2 unconfirmed steps in a row

Status: taken.

A `replan` answer counts as one refused proposal for the current step.

The Guide marks the route failed, records a failure in the RouteStore, and offers the next route (F11).

- **Why:** a person stuck on one step for more than about 3 attempts loses confidence quickly.
- **Rejected:** a time limit, which punishes slow readers.
- **Cost accepted:** a route that would have worked on the fourth try is abandoned.
- **The discriminator:** reopen if acceptance tests show routes switching while the person was still making progress.

### Step checking

#### D14 — A target is valid only when it has area, the expected type, is enabled and wins the hit-test at its centre

Status: taken.

- **Why:** in the spike, the name "Système" matched the window's system menu with a `[0,0,0,0]` rectangle, and a covered browser still had its button in the tree.
- **Rejected:** matching by name alone.
- **Cost accepted:** a hit-test per tick while the box is shown, roughly every 150 ms.

#### D15 — A step is confirmed by the before/after difference on a settled screen, after the person acts

Status: taken.

The Step Checker takes the before snapshot when the box appears. It waits for the expected change. If the change is already present within the 1.5 s settle window, before any action can have happened, the step is refused as not testable. After the wait limit with no change, the Guide asks "Est-ce que ça a marché ?" (F23).

- **Why:**
  - In the spike, a loading page showed the expected element by itself.
  - Settings Home already shows "Écran", so a fixed name proves nothing.
- **Rejected:** waiting for a fixed element name.
- **Cost accepted:** the person waits up to 60 s before the guide asks, the spike's default.

#### D20 — The box hides whenever its target is covered or scrolled away, and the reveal hint replaces it

Status: taken.

- **Why:** a box drawn over another window points at the wrong thing (spike check 5).
- **Rejected:** drawing the box regardless of visibility.
- **Cost accepted:** the box may flicker while windows move.

#### D46 — A typing step moves on by itself once its field reports filled and loses the focus; otherwise the guide asks whether the person has finished

Status: taken.

A step whose `Expectation` has `target_filled` waits on its target's `filled` (D29) and `focused`:

| Target | Focus | The guide |
|---|---|---|
| filled | left the field | says « Je vois que le champ « {field} » est rempli. » and confirms the step (`step_done`) |
| filled | still in the field 6 s after it first reported filled | asks « Avez-vous fini de remplir le champ « {field} » ? »; « oui » confirms the step (`step_done`) |
| not filled | any | waits, and the wait limit's question applies (D15) |
| `unknown`, as password fields always are | left the field | asks the same question; « oui » confirms the step, logged `step_done` with the text `confirmed by the person` |

« C'est fait » answers the question before it is asked: on a filled field the guide says « Je vois que… » and confirms the step; on an `unknown` one, the person confirms it. On an `unknown` field, « oui » to the wait limit's question (F23) is the person's confirmation too.

A step confirmed by the person never counts toward D19's unconfirmed steps. A typing step never needs to read its field (D31): clicking into the field and typing are one step. The Step Checker refuses a `target_filled` step whose target is not editable, and refuses it as not testable when the target already reports filled (D15).

- **Why:**
  - A field reports filled from its first character, so the bit alone would end the step while the person is still typing.
  - A step the PC can confirm moves on without a question: asking at each field is tedious.
  - Windows hides whether a password field holds text, so the person's word is the only evidence; the step after it, such as Continue, is confirmed on screen.
- **Rejected:**
  - Leaving typing steps unconfirmed, which fails a route on email then password (D19).
  - A press of « C'est fait » after every field.
  - Noticing the field's changes to detect a pause in typing, which reads more of the field than D29 allows.
  - Confirming a password step through the next step, which keeps a step pending across steps.
  - One step per form, which depends on the model obeying.
- **Cost accepted:**
  - A wrong « oui » on a password field is noticed only at the next step.
  - A slow typist still in the field after 6 s is asked whether they have finished.

### Privacy

#### D5 — Screenshots black out the inside of every text box

Status: taken.

The Redactor blacks out every `Edit` element and every `IsPassword` element. Standing exceptions, such as the browser address bar, are added one at a time as their own decisions. A one-step exception the person grants is D31. When `Snapshot.unreadable` is above zero, the whole window is blacked out and the step relies on the element list.

- **Why:** revealing a password rebuilds the field with a new id, a new automation id and a new name. Only its rectangle stays, so tracking password fields by identity fails.
- **Rejected:** blacking out password fields only.
- **Cost accepted:** the model cannot read the address bar, so it cannot check the site's domain until that exception is decided.

#### D31 — Every editable area is blacked out, rich-text editors included; the person may unmask one area for one step the plan needs it for

Status: taken.

The Redactor blacks out every element that accepts typing, not only `Edit` controls: rich-text editors such as a webmail compose area are covered too. The rule that recognises them is settled on the M2 test scenarios. When a confirmed plan step needs to read an area, for example to check that an email address was typed correctly, the Guide asks "Y a-t-il des informations personnelles ici ?" and names what that means: email, postal address, names, card number, password. On "non", that area is sent without its black box for that step only.

- **Why:**
  - A compose area can hold anything the person wrote, so it is treated like a text box.
  - Some steps can only be checked by reading what was typed.
- **Rejected:**
  - Blacking out `Edit` controls only: a rich-text editor may not be one.
  - Asking before every screenshot and sending it unblacked on "non": one wrong answer leaks the whole screen.
- **Cost accepted:** a step that needs to read an area asks the person one more question.

#### D6 — No field's value leaves the Observer

Status: taken.

The Observer reads a field's value only to compute whether it is filled (D29), and drops the value at once. Learned routes, log entries and model requests hold labels and sentences, never field contents.

- **Why:** the guide needs a field's position, label and whether it is filled, not its value (F25).
- **Rejected:** passing values on and filtering them later, which spreads the data across components.
- **Cost accepted:** the value is in the Observer's memory for the instant of the check.

#### D29 — The Observer reports whether a field is filled, and only that bit reaches the model

Status: taken.

`Element.filled` is true, false or unknown. The Observer computes it from the Value pattern's length and keeps nothing else. Password fields, whose value Windows does not expose, report unknown.

- **Why:**
  - Whether a field is filled is not private information.
  - It lets the guide say "the email field is still empty" and confirm a typing step.
- **Rejected:** no filled information, which leaves typing steps unconfirmable.
- How a typing step is confirmed: D46.
- **Cost accepted:** the Observer must handle a field's value, if only for an instant.

### Model access

#### D8 — Providers are a list of OpenAI-compatible endpoints, one active, Blade always present but never preselected

Status: taken.

Setup shows the list. The person picks providers and pastes a key for each. One is active; the others are spares the person switches to in settings. Blade's entry ships with `base_url` `https://api.models.blade.sh/v1`.

- **Why:**
  - One protocol covers many providers.
  - Asking only for a key keeps setup short.
- **Rejected:**
  - A relay of our own: drops "the person's own account" and adds a server.
  - Automatic fallback between providers: the person would not know which provider sees their screen.
- **Cost accepted:** when the active provider fails, the person must switch by hand.

#### D32 — deskhelper gives no guarantee about what a provider does with the requests it receives

Status: taken.

Whatever the provider, Blade included, deskhelper makes no claim about logging, retention or training on what it sends. Its own protections are limited to what leaves the PC: blacked-out editable areas (D5, D31), no field values (D6, D29), page text marked as data (D10). Setup says so in one plain sentence when the person picks a provider.

- **Why:** deskhelper cannot verify or enforce any provider's terms, and they change without notice.
- **Rejected:** vetting each provider's terms, which would be a claim deskhelper cannot keep.
- **Cost accepted:** a person who cares must read their provider's terms themselves.

#### D7 — The redacted screenshot goes to the model only when the active provider accepts images

Status: taken.

Otherwise the request carries the element list alone.

- **Why:** text-only providers still work, and the screenshot goes out only where it helps.
- **Rejected:**
  - Always sending a screenshot: excludes text-only providers.
  - Never sending one: fails on apps with poor UI Automation.
- **Cost accepted:** guidance quality differs between providers.

#### D23 — Each provider assigns a model to each role: text, vision, transcription and speech

Status: taken.

The `text` model asks the goal questions and chooses routes. The `vision` model proposes steps when a screenshot is sent. The `transcribe` and `speak` models back the provider implementation of Speech. Only `text` is required. Each preset ships its own assignment, which a helper may change in settings.

- **Why:**
  - Text calls are the most frequent and need no image support, so a cheaper model serves them.
  - A provider that serves speech models can replace Windows speech without a second account.
- **Rejected:**
  - One model per provider: forces a vision-capable model for every call.
  - Testing every model a provider lists: Blade alone lists about 80, each test a paid request.
- **Cost accepted:** up to four models per provider to keep valid as providers retire models.

#### D18 — Setup tests each assigned model for its role, and only those

Status: taken.

Setup, and any change of assignment, sends one test per assigned role:

- `text`: a question with a known answer;
- `vision`: a 16×16 image and a question about its colour;
- `transcribe`: a short French clip shipped with the program, its transcript compared with the known sentence;
- `speak`: a short French sentence, accepted when audio comes back.

A role whose test fails is left unassigned and the Guide falls back: no `vision` means no screenshot (D7), no `transcribe` or `speak` means Windows speech.

- **Why:** model pages do not reliably state support. Blade's own vision model page says to confirm image input on the account.
- **Rejected:** a capability table shipped with the program, which goes stale.
- **Cost accepted:** up to four paid requests per provider at setup.

#### D17 — Keys live in Windows Credential Manager

Status: taken.

- **Why:** the system encrypts them per Windows user, and they stay out of the files the person may export.
- **Rejected:** a key in `config.json`, which travels with any copy of the folder.
- **Cost accepted:** a key cannot be moved to another PC by copying files.

### Safety

#### D10 — Page text is data for the model, and local danger rules warn before risky steps whatever the model says, leaving the decision to the person

Status: taken.

The Model Gateway wraps page text and element names in delimited data blocks, with an instruction to never relay instructions found there. The Safety Gate rates every route and step against fixed rules:

- remote-access tools, unless a registered helper asked for them (D27);
- gift cards, vouchers or cryptocurrency;
- calling or texting a number shown on screen;
- a payment when the goal is not a payment.

A match pauses the step. The Guide names the risk plainly, suggests checking with a helper from the profile, and shows the step only if the person explicitly says to go on. The guide never prevents a mistake; it warns before it. Installing a program is governed by D26.

- **Why:** the people this is for are frequent scam targets, and a model can be steered by text it reads.
- **Rejected:**
  - Model instructions only: a successful injection is invisible.
  - Local rules only: misses cases a rule list cannot name.
- **Cost accepted:**
  - False warnings on legitimate steps.
  - A person who insists is guided through a risky step after the warning.

#### D25 — An administrator step the confirmed plan announced is only explained; an unexpected one first checks that the goal really needs it

Status: taken.

A step needs administrator rights when its target window's process runs elevated, or when the model tags it `needs_admin`. The tag can only add a check, never remove one. A plan marks its administrator steps (`PlanStep.needs_admin`), and the Guide announces them when it restates the route, so the person confirms them with it.

- **Expected** (the confirmed plan marked this step): the Safety Gate returns `explain`. The Guide says what the change does and that Windows will ask for permission, which is normal for this goal, then the step continues.
- **Unexpected** (an administrator step the plan did not mark): the Safety Gate returns `check_goal`. The Guide explains the change and asks whether it is needed for the goal:
  - **yes, it is part of the goal:** the step continues, and later administrator steps of this route count as expected;
  - **no:** the goal may have been badly expressed, so the Guide goes back to the goal questions (F07);
  - **the person does not know:** the Guide recommends asking a helper from the profile before going on, and shows the step only if the person explicitly says to go on.

- **Why:**
  - Administrator changes are where a mistake or a scam costs the most.
  - An administrator step inside an ordinary goal often means the goal was misunderstood.
- **Rejected:**
  - Stopping every administrator step: rules out administrative goals, which the guide must help with.
  - Continuing with a warning only: a person who does not know is guided into a change they cannot judge.
  - Asking before every administrator step: alarms the person when the permission prompt is the normal path for their goal.
- **Cost accepted:** an administrator step the plan forgot to mark gets the question even in an administrative goal.

```mermaid
sequenceDiagram
    actor P as Person
    participant G as Guide
    participant Sa as Safety Gate
    participant S as Stores
    G->>Sa: rate(step)
    Sa-->>G: check_goal, step not in the plan's admin steps
    G->>P: speak("Cette étape modifie un réglage de l'ordinateur. Est-ce nécessaire pour payer votre facture ?")
    alt yes
        P-->>G: "Oui"
        G->>S: append log admin_confirmed
    else no
        P-->>G: "Non"
        G->>P: speak("Que voulez-vous faire exactement ?")
    else does not know
        P-->>G: "Je ne sais pas"
        G->>S: append log safety_warning
        G->>P: speak("Je vous conseille de demander d'abord à Marie. Voulez-vous quand même continuer ?")
    end
```

Caption: an unexpected administrator step asks before it shows the box. **A person who does not know is never guided into an administrator change.**

For an expected step, the Safety Gate returns `explain` and only the Guide's explanation runs: "Windows va vous demander une autorisation. C'est normal pour changer ce réglage."

#### D26 — An install from a verified source is only explained; an unverified one is not blocked but is announced as unconfirmed

Status: taken.

A program counts as verified when the plan named it in `PlanStep.install` and one of these holds:

- it is installed through the Microsoft Store app;
- the downloaded installer's SHA-256 matches the winget catalogue's manifest for that program;
- the downloaded installer carries a valid Authenticode signature whose signer is the publisher the plan named.

The checks run locally on the installer file in the person's Downloads folder, before the Guide asks them to open it.

- **Verified:** the Safety Gate returns `explain`, treated like an expected administrator step (D25).
- **Not verified:** the Safety Gate returns `warn`. The Guide says that the program's authenticity and safety are not confirmed, and that if they are unsure, they should ask a helper from the profile. The step continues if the person goes on.
- **Remote-access tool:** D27 applies before this check.

- **Why:**
  - Installing software is part of computer management, which the guide must help with.
  - A signature or a catalogue hash is checked on the PC, without asking the model and without reading the address bar.
- **Rejected:**
  - Stopping every install: rules out a common task.
  - Microsoft Store only: much software is not in the Store.
  - Blocking unverified installs: much legitimate software is unsigned, and the person stays in charge.
- **Cost accepted:**
  - Reading the winget catalogue is a network call to a source outside the PC.
  - An unverified install can still happen after the warning.

#### D27 — A remote-access tool is guided only when the person says a registered helper asked for it

Status: taken.

Before a step installs or opens a remote-access tool, the Guide asks who asked for it:

- **a helper registered in the profile:** the Guide reminds the person that if anything looked suspicious (a new phone number, an unusual way of asking, urgency), they should first call that helper by their usual means to check. Then the step continues, under D26 for the install;
- **anyone else**, such as an unknown caller, someone presenting as Microsoft or the bank: the Guide gives a scam warning, and shows the step only if the person explicitly says to go on;
- **the person is unsure:** the Guide suggests contacting a helper first, and shows the step only if the person explicitly says to go on.

- **Why:**
  - A helper may legitimately set up remote access to help from afar.
  - Remote access is the tool most phone scams ask for, often from someone posing as a relative.
- **Rejected:**
  - Stopping every remote-access tool: blocks a helper's legitimate setup.
  - Requiring a call-back every time: too heavy when the helper is sitting next to the person.
- **Cost accepted:** a scammer who convinces the person they are the helper gets through, unless the person heeds the reminder.

### Speech

#### D9 — Speech sits behind one interface, with Windows built-in speech as the default implementation

Status: taken.

- **Why:**
  - Windows speech is free, offline and keeps audio on the PC, so it can be tried at once.
  - Recognition quality for older speakers is uncertain, so the provider implementation on the active provider's speech models (D23) stays possible. Windows speech remains the default, and the provider one sends the person's voice off the PC, so it is switched on in settings, never by default.
- **Rejected:** committing to one engine now.
- **Cost accepted:** an interface to maintain before a second implementation exists.

#### D44 — Only the person ends a session; silence and a missing microphone never do

Status: taken.

1. **No microphone:** when none is found at start, the person answers by typing in the panel or with its buttons. A question then waits with no time limit.
2. **Microphone lost:** when the microphone fails during a session, deskhelper says `mic_lost` once, and the rest of the session is typed.
3. **Silence:** with a microphone, a question met by silence is said again once, after `did_not_hear`. After a second silence, deskhelper says `waiting_for_you` and stops listening. The question stays on the panel, answered by typing or a button. « Répéter » asks it again and listens again.
4. **Closing:** closing the panel ends the session and hides the box. The session stays unfinished in the log, so the next help press offers to resume it (F29).
5. **Updates:** an open session holds back an update for as long as it stays open (D42).

- **Why:** a session that ends while the person is still in front of it leaves them alone mid-task. A person who stepped away finds the question still waiting.
- **Rejected:**
  - Ending a session after a run of silences: it decides for the person.
  - Closing a waiting session for an update after a period of inactivity: the update can wait.
- **Cost accepted:** a session left open delays updates, for days if the panel stays open.

#### D45 — A session that reaches its goal waits for the person's thanks; one that cannot go on offers to retry, give up or ask a helper

Status: taken.

1. **Goal reached:** the panel shows `goal_reached` and the button `thanks_done`.
   - Reaching the goal logs the end of the session as finished, so a crash before the press never offers a finished task for resume.
   - Pressing the button, or closing the panel, closes the panel and returns the Guide to `Idle`.
   - Until then the session is open, and holds back updates (D44).
2. **Blocked:** when no route is left or the model cannot be reached, the panel names the problem and shows three buttons. The Guide waits in `Blocked` until one is pressed or the panel closes.
   - Problem named, for no route left: `no_route_left`, naming the step where the last route stopped.
   - Problem named, for the model unreachable: `model_unavailable`.
3. **« Réessayer »:**
   - For no route left: back to the step where the last route stopped. Its confirmed steps stay done, and that step's counts of D19 start again. The model sees the live screen, so it may propose the step afresh or answer `replan` (D4).
   - For the model unreachable: the request that failed is sent again, and the session goes on where it stopped.
   - A retry that fails again comes back to `Blocked`.
4. **« Abandonner »:** says `abandoned`, logs the end of the session as abandoned, and closes the panel. The next help press does not offer to resume it.
5. **Helper button:** labelled `ask_helper_button`, with the profile's helper or `une personne de confiance`.
   - Pressing it says `ask_helper_summary` and shows the summary on the panel: the goal, each route tried and the step where it stopped, and the steps confirmed.
   - The summary is built from the session's log entries, so it holds no field value (F25).
   - deskhelper writes the summary as a PDF in `Documents\deskhelper\`, then opens a draft email to the helper's `email`, with the PDF attached, through `MailDraft`. The person presses « Envoyer »; deskhelper sends nothing (F13). With no `email`, the recipient is left empty.
   - With no desktop mail program, `MailDraft` answers `NoMailProgram`. The Guide says `ask_helper_guided` and starts a new session, whose goal is to send the PDF to the helper from the person's own mail. The stuck session stays unfinished, and resume offers the latest unfinished session, so it is offered after the sending session ends (F29).
   - The session stays unfinished: the panel stays open on the summary, and closing it leaves the session resumable with the helper there (F29).

- **Why:** a person stuck at the end of a session decides what happens next. Retrying the step keeps the progress made, since restarting a whole task discourages the people deskhelper is for.
- **Rejected:**
  - Ending the session on its own with a sentence: it leaves the person alone with no next move.
  - Retrying from the goal or replanning the whole route: it makes the person redo steps already done.
  - deskhelper sending the email itself: it contacts someone on the person's behalf (F13), and needs a mail account and its keys.
- **Cost accepted:**
  - The Guide keeps the last failed model request and the stopped route's position for the length of a session.
  - A draft opens with the attachment only in a desktop mail program; webmail costs the person a guided session.
  - The profile holds each helper's email address.

### Panel and process

#### D3 — The panel is drawn by Tauri in a distinct, large and warm look

Status: taken.

- **Why:**
  - A panel that looks like Windows blends into the windows the person is lost in.
  - Look B is plain CSS, and WebView2 exposes the panel to screen readers and high-contrast mode.
- **Rejected:**
  - Integrated Windows 11 look (A), classic controls (D): they blend in.
  - Restyled egui (C): weaker accessibility.
- **Cost accepted:** a web layer and a bridge between JavaScript and Rust.

#### D21 — The target box is native layered windows, separate from the Tauri panel

Status: taken.

- **Why:** the spike proved click-through layered windows aligned at 175 % and 100 % scaling, and a web view cannot be click-through.
- **Rejected:** drawing the box in a transparent Tauri window.
- **Cost accepted:** two drawing stacks in one program.

#### D16 — One process, one instance

Status: taken.

A second launch focuses the running instance.

- **Why:** the Stores have a single writer only if there is a single process.
- **Rejected:** a background service plus a UI process, which needs inter-process messaging for no v1 gain.
- **Cost accepted:** a crash ends the session; the log allows resuming (F29).

#### D2 — Rust for every component

Status: taken.

- **Why:** a small native binary, with the `windows` crate for the full API and the `uiautomation` crate for convenience.
- **Rejected:**
  - Python, packaged: large install, frequent antivirus false positives.
  - C#: fine, but not chosen.
- **Cost accepted:** fewer online examples than Python or C#, and the spike is rewritten.

### Learning and records

#### D12 — Learned routes stay on the PC and move between PCs only by a file the person exports

Status: taken.

- **Why:** no server, and the person decides what leaves the PC.
- **Rejected:** a shared route service.
- **Cost accepted:** each household learns on its own.

#### D13 — The session log is plain text, one file per day, deleted after 30 days

Status: taken.

Pruning runs at every start and every 24 h, and deletes day files older than 30 days (F28).

- **Why:** a day file can be deleted whole, so no record is half-pruned.
- **Rejected:** a database, which is opaque to the person and to a helper reading it.
- **Cost accepted:** a session crossing midnight spans two files.

### Shipping

#### D11 — Releases are signed with deskhelper's own self-signed certificate, which the installer adds to the PC's trusted roots

Status: taken.

The release machine signs the installer, the program and every update package. The installer adds the certificate's public part to the machine's Trusted Root store, which `uiAccess` requires (D22). A bought certificate can replace it without changing anything else.

- **Why:**
  - `uiAccess` works only for a program signed by a certificate the PC trusts.
  - A certificate costs roughly €69–300 a year for an individual in the EU, and the group is small.
- **Rejected:**
  - A bought OV certificate now: the cost, for a small group.
  - Unsigned: rules out `uiAccess`, so administrator windows stay out of reach.
- **Cost accepted:**
  - Every PC with deskhelper trusts anything signed with our key, so a stolen key could sign malware those PCs accept. Rotating the key is D30; making the trust safer is Q7.
  - The installer itself is not yet trusted when first run, so the person sees the SmartScreen warning once, with a printed sheet to get past it.

#### D22 — deskhelper installs once per PC in Program Files, marked `uiAccess`, so it can read and draw over administrator windows

Status: taken.

The installer asks for administrator rights once. Updates are downloaded, checked and installed by the Updater, run by scheduled tasks as SYSTEM (D41). Per-user files stay under `%LOCALAPPDATA%\deskhelper\`.

- **Why:**
  - The person wants help with every kind of computer management, administrative tasks included.
  - Without `uiAccess` or running as administrator, Windows hides administrator windows from the program.
  - `uiAccess` reaches those windows while the program itself runs without administrator rights.
- **Rejected:**
  - Per user with no administrator prompt (Velopack): administrator windows stay out of reach.
  - Screen reading as administrator, started at logon: the model-driven program would always hold administrator rights, and it works only on administrator accounts.
- **Cost accepted:**
  - One UAC prompt at install, plus an updater running as SYSTEM that must refuse any package not signed by our key.
  - Velopack's per-user flow does not fit, so the installer and the update task are our own (D39).
  - The UAC prompt itself stays invisible to every program, so the guide describes it by voice.

#### D28 — The update feed is the GitHub Releases of the deskhelper repository: the `pilot` PC takes release candidates, every other PC only final releases

Status: taken.

Versions follow semantic versioning. A release candidate carries a `-rc.N` suffix, e.g. `v1.3.0-rc.2`; a final release has none, e.g. `v1.3.0`. The Updater reads the repository's releases over HTTPS. A PC on `pilot` takes the newest version, candidate or final; a PC on `group` takes the newest final version. Promoting to the group is releasing `vX.Y.Z` from the same commit as the release candidate that passed on the pilot PC.

- **Why:**
  - GitHub Releases serves files over HTTPS at no cost and keeps every past version.
  - The version itself says which channel a release is for, so no flag or second feed is needed.
- **Rejected:**
  - A static site or storage bucket of our own: one more thing to run.
  - The GitHub pre-release flag as the channel: a flag edited by hand, invisible in the version the program reports.
- **Cost accepted:**
  - The final release is a second build of the validated commit, not the exact package tested on the pilot PC.
  - The releases must be readable without signing in, so the repository, or at least its releases, is public.

#### D30 — The signing certificate can be rotated through updates, and the old one is removed afterwards

Status: taken.

The Updater trusts a list of certificates, shipped with the program and installed in the PC's Trusted Root store. Rotation takes two releases:

1. **Bridge release**, signed with the old key: it carries the new certificate. The update task adds it to the Trusted Root store and to the Updater's trust list.
2. **Switch release**, signed with the new key: once it runs, the update task removes the old certificate from both.

The Updater never skips a bridge release: a PC two versions behind installs the bridge first. Each certificate is issued for 2 years, and a rotation starts at least 3 months before expiry, since an expired self-signed certificate breaks the `uiAccess` signature check.

- **Why:**
  - It limits how long one key is trusted, and lets a suspected key be retired, without reinstalling on any PC.
  - It keeps the self-signed choice (D11) without a yearly certificate cost.
- **Rejected:** reinstalling by hand to change the certificate, which a self-installing person cannot do.
- **Cost accepted:**
  - A stolen old key can still sign a fake bridge release until the switch release has reached every PC.
  - The Updater must ship this logic in M1, before the first rotation is needed.

#### D41 — The Updater runs only as SYSTEM: it downloads, checks and installs, and deskhelper never handles a package

Status: taken.

Two scheduled tasks run `dh-update-task`:

- `deskhelper\update-check`: when Windows starts, at each sign-in and every 24 h. It downloads and checks the newest eligible installer, then writes `update-ready.json`.
- `deskhelper\update-apply`: started on demand by deskhelper, which every account may do. It installs the ready package (D42).

Every check pins the signer: the installer's signature must be valid and its certificate's thumbprint must be in the installed `trust.json`. A valid signature from any other publisher is refused.

- **Why:** nothing the person's account can write is ever run as SYSTEM.
- **Rejected:**
  - deskhelper downloads, the task checks again: a package could be swapped between the two checks.
  - A Windows service: a resident SYSTEM process with more attack surface.
- **Cost accepted:** two scheduled tasks, and an on-demand task every account may start.

#### D42 — An update is the signed installer, run silently once deskhelper has closed itself; the Updater then reopens it

Status: taken.

1. deskhelper reads `update-ready.json` at start and every 10 minutes while no session is running. When it names a newer version, deskhelper starts `deskhelper\update-apply`, waits up to 60 s for the Updater to note it, then exits. Unnoted, it stays open and tries again at its next read.
2. The Updater notes every session where deskhelper runs, writes `apply-noted`, and waits up to 60 s for each to exit. If one is still running, it stops and tries again at the next check.
3. It checks the package again, runs it with `/S`, and reopens deskhelper as the signed-in person in each noted session.

- **Why:** install and update follow one code path, so one test covers both.
- **Rejected:**
  - Swapping files in place: the task would repeat the installer's work.
  - Only at sign-in: people rarely sign out, so updates would wait for days.
- **Cost accepted:** the panel disappears for about 10 s during an update.

#### D43 — The channel is a hidden setting of the panel, stored machine-wide in a file every account may change

Status: taken.

A PC with no channel file is on `group`. Tapping the version number 5 times on the panel's about screen shows the channel switch.

- **Why:**
  - Only the pilot PC ever changes it, so it stays out of the person's way.
  - The channel widens nothing: both channels install only packages our key signed, so it needs no administrator rights.
- **Rejected:**
  - An installer flag: a command line only you would use.
  - The installer's version deciding: switching would mean reinstalling.
- **Cost accepted:** any program running as the person can move the PC to `pilot`, which then receives release candidates.

#### D1 — deskhelper never sends input to another program


Status: taken.

No component calls `SendInput`, a UI Automation `Invoke`, `SetValue`, `Scroll` or a window-move function on another program.

- **Why:** show, don't do (F18).
- **Rejected:** "do it for me" as an option.
- **Cost accepted:** every step takes the person's own action.

### Code structure and delivery

#### D33 — The core is platform-free; Windows is reached only through traits in `dh-ports`, implemented in `dh-win-*` crates

Status: taken.

- **Why:**
  - All session, checking, safety and model logic builds and tests on Linux, where the implementing agent works.
  - Fakes make every behaviour testable without a screen.
  - A reader finds every Windows call in four crates.
  - Supporting another OS later means writing its own adapter crates, with the core unchanged.
- **Rejected:** Windows calls inside the component crates behind `cfg(windows)`, which spreads platform code across the tree.
- **Cost accepted:** one trait and one fake per capability, maintained alongside the adapter.

#### D34 — The Guide is a state machine with no I/O, run by one thread, with no async code in the core

Status: taken.

`Guide::handle(event) -> Vec<Command>` holds every decision. The runner thread executes commands through the ports and feeds results back as events. HTTP calls are blocking, through `ureq`.

- **Why:**
  - Each behaviour is a test that feeds events and checks commands, with no timing involved.
  - Synchronous code reads top to bottom, which keeps the code easy to follow for a human.
  - One session runs at a time, so concurrency inside the core buys nothing.
- **Rejected:**
  - Tokio async in the core: colours every function and makes the order of effects harder to follow.
  - The Guide calling ports directly: decisions and effects mixed, tests need threads.
- **Cost accepted:** the runner thread is blocked during a model call, so the person hears "Je réfléchis…" instead of seeing progress.

#### D35 — The panel is written in Leptos, rendered in Tauri's web view

Status: taken.

- **Why:**
  - You chose a Rust UI in the web view.
  - Leptos is the most active of the Rust web UI libraries, and its fine-grained signals suit captions and step updates.
  - The panel shares `dh-types` and `dh-text` with the core, so a message shape cannot drift.
- **Rejected:**
  - Yew: a slower pace of releases and a heavier virtual DOM.
  - Dioxus: its web view mode replaces Tauri rather than living in it.
- **Cost accepted:** fewer examples than JavaScript frameworks, and a wasm build in the gate.

#### D36 — Tests run in four tiers; Windows integration runs on a GitHub-hosted runner, and your PC validates every milestone

Status: taken.

The tiers are in Tests above. M1's first CI run proves whether the hosted Windows runner has an interactive desktop for UI Automation and the box. If it does not, those tests move to a self-hosted runner on a PC you choose, and the rest stays hosted.

- **Why:**
  - The agent gets a full signal on every push without your PC.
  - You validate each milestone on a real Windows 11 screen, as you asked.
- **Rejected:** Windows tests only on your PC, which makes every change wait for you.
- **Cost accepted:** hosted runners are Windows Server with no French speech, so speech and scaling are proven only on your PC.

#### D37 — Release builds are signed on the release machine; CI only ever uses a throwaway test certificate

Status: taken.

The release machine is your Linux machine: it cross-builds with `cargo-xwin`, packages with `makensis` and signs with `osslsigncode`. If the cross-build fails, CI builds the unsigned programs and the release machine signs and packages them.

- **Why:** the release key never reaches GitHub, which limits who can sign what every PC trusts (D11).
- **Rejected:** the release key in GitHub Actions secrets, which makes a compromised workflow a compromised trust root.
- **Cost accepted:** a release needs your machine and one command, `cargo xtask release`.

#### D38 — Every stored file is JSON with a schema version, replaced whole through a temporary file

Status: taken.

- **Why:**
  - A crash or power cut never leaves half a file.
  - A newer file is left untouched by an older program, so a rollback loses nothing.
  - JSON stays readable by a helper or a developer.
- **Rejected:** SQLite: more robust under concurrency, which a single writer does not need, and opaque to a person reading it.
- **Cost accepted:** each change rewrites the whole file, fine at these sizes.

#### D39 — The installer is Tauri's NSIS bundle in per-machine mode, and updates are applied by our own `dh-update-task`

Status: taken.

The app's manifest sets `uiAccess`. The NSIS installer installs into Program Files, adds the trust root (D11), and registers the SYSTEM scheduled tasks that run `dh-update-task`. An update is the same installer, run silently (D42).

- **Why:**
  - Tauri builds the NSIS installer with no extra tool.
  - `dh-update-task` verifies signatures and rotates certificates (D30), which no off-the-shelf updater does for our trust root.
- **Rejected:**
  - Tauri's own updater: it applies updates as the user, which cannot write to Program Files.
  - WiX MSI: more ceremony for the same result.
- **Cost accepted:** the update task is our code, so its signature check is ours to get right, and T3 tests it.

#### D40 — Errors are typed per crate, panics are denied, and diagnostics never hold the person's data

Status: taken.

- **Why:**
  - A failed port must become a sentence for the person, never a crash.
  - Diagnostics help a developer without becoming a second copy of the person's data.
- **Rejected:** `anyhow` throughout, which loses which failures the Guide can handle.
- **Cost accepted:** an error enum per crate to maintain.

#### D47 — Unsafe code lives only in the `dh-win-*` adapters, allowed one function at a time

Status: taken.

Every other crate keeps `unsafe_code = "forbid"`. Each `dh-win-*` crate denies unsafe code at crate level and allows it on the functions that call Windows. Each unsafe block carries a one-line `SAFETY` note naming the invariant it relies on. No port method takes or returns a raw pointer or handle.

- **Why:** Win32 calls are unsafe in Rust; confining them to the adapters keeps the platform-free core free of unsafe code (D33).
- **Rejected:**
  - Calling `schtasks.exe`, `certutil.exe` and PowerShell: their output is localised, so parsing it breaks on a French Windows.
  - Allowing unsafe code in every crate, which loses the core's guarantee.
  - Third-party wrapper crates, each one more dependency running as SYSTEM in the Updater.
- **Cost accepted:** our own FFI code to review, in crates the Updater runs as SYSTEM.

## Interactions

The person is the only external caller. Each operation below is one scenario.

### First run

What happens when the person starts deskhelper for the first time.

```mermaid
sequenceDiagram
    actor P as Person
    participant Pa as Panel
    participant G as Guide
    participant M as Model Gateway
    participant C as Credential Manager
    participant S as Stores
    P->>Pa: Open deskhelper
    Pa->>G: first_run()
    G->>Pa: Provider list screen
    P->>Pa: Pick provider, paste key
    Pa->>G: provider_selected(id, key)
    G->>C: write(id, key)
    G->>M: probe(id)
    alt key refused
        M-->>G: 401
        G->>Pa: "Cette clé ne fonctionne pas"
    else key accepted
        M-->>G: ok, roles that passed their test
        G->>S: write config.json
        G->>Pa: Profile questions
        P->>Pa: Devices, helpers, preferences
        G->>S: write profile.json
    end
```

Caption: setup follows a script with no model reasoning in it. **The model is called only to test the key.**

### Start a session and set the goal

What happens when the person asks for help.

```mermaid
sequenceDiagram
    actor P as Person
    participant Pa as Panel
    participant G as Guide
    participant Sp as Speech
    participant M as Model Gateway
    participant S as Stores
    P->>Pa: Help button
    Pa->>G: start_session()
    G->>S: append log goal start
    G->>Sp: speak("Que voulez-vous faire ?")
    P->>Sp: "Aller sur mon compte d'eau"
    loop at most 3 questions
        G->>M: next_goal_question(transcript)
        M-->>G: question or goal
        G->>Sp: speak(question)
        P->>Sp: answer
    end
    G->>Sp: speak("Vous voulez payer votre facture d'eau, c'est bien ça ?")
    P->>Sp: "Oui"
    G->>S: append log goal confirmed
```

Caption: the goal is confirmed by the person before any route is chosen. **No question asks for data, only for what the person wants to do.**

### Choose a route

What happens once the goal is confirmed.

```mermaid
sequenceDiagram
    participant G as Guide
    participant S as Stores
    participant M as Model Gateway
    participant Sa as Safety Gate
    actor P as Person
    G->>S: learned_routes(goal_kind)
    G->>M: propose_routes(goal, profile resources, learned)
    M-->>G: RouteProposal
    G->>Sa: rate(routes)
    Sa-->>G: routes with their warnings
    G->>G: rank unwarned first, then on-PC, then success score
    G->>P: speak(route summary)
    P-->>G: "D'accord"
    G->>S: append log route_chosen
    alt validated route exists
        G->>S: learned_route(route_id, app_key)
        S-->>G: LearnedRoute
    else no validated route
        G->>M: plan_route(goal, route, snapshot)
        M-->>G: RoutePlan
        G->>Sa: rate(plan)
        Sa-->>G: pass
    end
    G->>P: speak("Il y a 5 étapes. On commence.")
```

Caption: the model proposes routes, the PC ranks them, and a route with no validated plan gets one before the first step. **A route or plan the Safety Gate warns about ranks last and is offered with its warning.**

### Guide one step on the PC

What happens for each step on the PC.

```mermaid
sequenceDiagram
    actor P as Person
    participant G as Guide
    participant O as Observer
    participant R as Redactor
    participant M as Model Gateway
    participant C as Step Checker
    participant Sa as Safety Gate
    participant Ov as Overlay
    G->>O: snapshot()
    O-->>G: Snapshot
    opt active provider accepts images
        G->>R: redacted_screenshot(snapshot)
        R-->>G: image
    end
    G->>M: propose_step(goal, plan, step_index, snapshot, image)
    M-->>G: StepProposal
    G->>C: before_check(proposal)
    alt hidden
        C-->>G: reveal hint
        G->>P: speak(reveal hint)
    else refused
        C-->>G: refused
        G->>M: propose_step again
    else valid
        C-->>G: checked step
        G->>Sa: rate(step)
        Sa-->>G: pass
        G->>Ov: show(rect, label)
        G->>P: speak(say)
        P->>P: clicks the target
        C->>O: poll every 150 ms
        alt change seen after settle
            C-->>G: done
            G->>Ov: hide()
        else wait limit reached
            C-->>G: unconfirmed
            G->>P: "Est-ce que ça a marché ?"
        end
    end
```

Caption: one step from snapshot to confirmation. **The person's click is the only action, and the Step Checker only reads.**

A typing step ends on its field instead of a change (D46). For a learned step, the Guide skips `propose_step` and resolves the step's `Selector` through the Observer. A `replan` answer sends the Guide back to `plan_route` with the current snapshot.

### Guide a step off the PC

What happens when a route goes through the phone.

```mermaid
sequenceDiagram
    actor P as Person
    participant G as Guide
    participant Pa as Panel
    participant Sp as Speech
    G->>Pa: show annotated picture
    G->>Sp: speak("Prenez votre téléphone et ouvrez l'appareil photo")
    P->>Pa: "C'est fait"
    G->>Sp: speak(next instruction)
    P->>Pa: "C'est fait"
```

Caption: the guide cannot see the phone. **The person's confirmation is the only check for an off-PC step.**

### Switch routes

What happens when a route fails.

```mermaid
sequenceDiagram
    actor P as Person
    participant G as Guide
    participant S as Stores
    G->>S: record failure(route_id)
    G->>S: append log route_failed
    G->>P: speak("Ce chemin ne marche pas aujourd'hui. On peut payer avec votre téléphone.")
    P-->>G: "D'accord"
    G->>S: append log route_chosen
```

Caption: a failed route is ranked lower, never excluded. **The next route is offered from the same ranked list.**

### Safety warning

What happens when a step matches a danger rule.

```mermaid
sequenceDiagram
    actor P as Person
    participant G as Guide
    participant Sa as Safety Gate
    participant S as Stores
    G->>Sa: rate(step)
    Sa-->>G: warn, rule gift_card
    G->>S: append log safety_warning
    G->>P: speak("Attention. On vous demande de payer avec une carte cadeau. C'est souvent une arnaque. Demandez d'abord à Marie. Voulez-vous quand même continuer ?")
    alt person goes on
        P-->>G: "Oui, je continue"
        G->>S: append log warning_overridden
        G->>P: show the step
    else person stops
        P-->>G: "Non"
        G->>P: speak("D'accord, on s'arrête là.")
    end
```

Caption: the warning comes from local rules and no model reply can lift it. **The person, never the guide, decides whether to go on.**

### Export and import learned routes

What happens when the person shares routes with another household.

```mermaid
sequenceDiagram
    actor P as Person
    participant Pa as Panel
    participant S as Stores
    P->>Pa: "Exporter mes chemins"
    Pa->>S: export_routes()
    S-->>Pa: routes file
    Pa->>P: Save dialog
    P->>Pa: "Importer des chemins", picks a file
    Pa->>S: import_routes(file)
    alt file valid
        S-->>Pa: n routes merged
    else invalid or holds a refused field
        S-->>Pa: refused
    end
```

Caption: routes move only by a file the person handles. **An imported route keeps its own score and is merged by `goal_kind` and `route_id`; a route already stored is kept as it is.**

### Resume an interrupted task

What happens when the person starts a session after an interruption.

```mermaid
sequenceDiagram
    actor P as Person
    participant G as Guide
    participant S as Stores
    P->>G: start_session()
    G->>S: last session without session_end
    S-->>G: goal, route_id, last step_done
    G->>P: speak("Vous payiez votre facture d'eau. On reprend ?")
    alt yes
        G->>G: continue route from next step
    else no
        G->>P: speak("Que voulez-vous faire ?")
    end
```

Caption: resuming reads the log only. **A resumed step is still checked against the live screen.**

### Update

What happens when a new version is published.

```mermaid
sequenceDiagram
    participant C as update-check task
    participant F as Update feed
    participant D as deskhelper
    participant A as update-apply task
    C->>F: GET releases
    F-->>C: newest eligible release, its release.json
    C->>F: GET installer
    C->>C: check sha256, signature and signer thumbprint
    alt package accepted
        C->>C: write update-ready.json
        Note over D: no session running
        D->>D: read update-ready.json
        D->>A: start
        D->>D: exit
        A->>A: wait for deskhelper to exit, check again
        A->>A: run installer /S
        A->>D: reopen in the person's session
    else package refused
        C->>C: delete it, write a diagnostic
    end
```

Caption: updates need no action from the person. **Nothing reaches Program Files without our signature, and an update never interrupts a session.**

Log pruning runs inside the Stores at start and every 24 h and has no caller.
