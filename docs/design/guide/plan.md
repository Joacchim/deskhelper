# Implementation plan

deskhelper v1 arrives in five milestones, each one an installable release. Each milestone runs on the pilot PC first, and reaches the group once its scope passes there.

## Rollout

The deployable units:

- **deskhelper**: the installer, the program and its SYSTEM update task (D22);
- **update feed**: the GitHub Releases of the deskhelper repository: release candidates (`-rc.N`) for `pilot`, final releases for `group` (D28);
- **trust root**: deskhelper's self-signed certificate, which the installer adds to each PC (D11);
- **test scenarios**: the hand-written step lists of M2, kept in the repository and never shipped.

| # | deskhelper | Feed channel | What the person gets |
|---|---|---|---|
| 1 | M1 | `pilot`, then `group` | An installed panel with a help button that guides nothing yet, and updates that arrive by themselves. |
| 2 | M2 | `pilot` only, release candidates | The group sees no change. The pilot PC runs the test scenarios. |
| 3 | M3 | `pilot`, then `group` | Spoken help with the person's own AI account, on any goal. |
| 4 | M4 | `pilot`, then `group` | The guide remembers routes that worked and switches route when one fails. |
| 5 | M5 | `pilot`, then `group` | Remembered routes can be exported to a file and imported. |

What carries the guarantee at each step:

- **The signature check of the update task.** From M1 on, no package reaches Program Files unless our key signed it.
- **The feed channel.** A milestone reaches the group only as a final release, built from the commit of the release candidate that passed its gate on the pilot PC.

The switch is step 3: M3 is the first release that gives the group real help, and the first that sends anything to a model.

## Phases

```mermaid
flowchart LR
    M1[M1 deskhelper installs itself<br/>and keeps itself up to date]
    M2[M2 The guide points at each step<br/>of a written step list and confirms it]
    M3[M3 The guide understands a spoken goal<br/>and guides it with the person's AI account]
    M4[M4 The guide remembers what worked<br/>and switches routes when one fails]
    M5[M5 Remembered routes move<br/>between PCs by file]
    M1 --> M2 --> M3 --> M4 --> M5
```

Caption: the milestones form one chain, each needing the one before. **Real help for the group appears at M3.**

| Milestone | Description | Features |
|---|---|---|
| M1 deskhelper installs itself and keeps itself up to date | The person installs it alone and sees the help button, and the signing key can be rotated by update; the guide guides nothing yet. | F01, F04, F05 |
| M2 The guide points at each step of a written step list and confirms it | On the pilot PC, the box, the checks, the reveal hints and the log work on the test scenarios; the group sees no change. | F17, F18, F19, F20, F22, F23, F27, F28 |
| M3 The guide understands a spoken goal and guides it with the person's AI account | Spoken help on any goal, with redaction and the safety rules; nothing is remembered between sessions. | F02, F03, F06, F07, F08, F09, F10, F12, F13, F21, F24, F25, F26 |
| M4 The guide remembers what worked and switches routes when one fails | Completed routes are reused and ranked, and an interrupted task can be resumed; routes stay on the PC. | F11, F14, F15, F29, F30 |
| M5 Remembered routes move between PCs by file | Export and import of remembered routes; nothing is shared automatically. | F16 |

### Orderings, and what forces them

- **M1 before everything.** Forced: people install alone, so every later release must arrive by itself (F04). The update task is the only way a release reaches the group.
- **Key rotation in M1.** Forced: a rotation is carried by updates, so the Updater must handle bridge releases before the first rotation is needed (D30).
- **M2 before M3.** Forced, falsifiability first: the Step Checker must be proven on fixed scenarios before the model proposes steps for it to check (D4, D14, D15). The rule recognising editable areas is settled there too, before M3 sends the first screenshot (D31).
- **Redaction, the Safety Gate and voice in M3, not later.** Forced: no screenshot leaves the PC unredacted (D5), and no model-proposed step reaches the person unchecked (D10). Voice lands with the model by choice.
- **M3 before M4.** Forced: a learned route is a plan that reached its goal (D4), and plans exist only from M3.
- **M4 before M5.** Forced: export needs learned routes.

### Test scenarios (M2)

Hand-written step lists in the `LearnedRoute` format, run on the pilot PC:

- pay a bill on the test page `spike/testpage/bill.html`;
- change a Windows setting that needs administrator rights;
- install a program, through an elevated installer.
- write in a webmail compose area, to settle which elements count as editable for the Redactor (D31).

They stay as regression scenarios for every later milestone.

### Final feature set

v1 is all of F01–F30. Its acceptance statement: on a group member's PC, the person completes each reference task unaided, from the help button to the goal:

- pay a bill online;
- change an account email;
- print a document.

### Deliberately not included

- Any server of our own, and any sharing of routes other than a file the person handles.
- Acting on the machine on the person's behalf.
- Languages other than French, and Windows versions other than 11.

### Validation gates

- **Each milestone:** its exit criteria, observed on the pilot PC, before it is copied to the `group` channel.
- **M3 and later:** the three reference tasks pass on the pilot PC within the milestone's scope.
- **v1:** the acceptance statement above, observed on at least one group member's PC.

### Later phases

- A bought signing certificate or a hardware-held key, replacing the self-signed trust (Q7).
- Provider speech as the default, if Windows recognition falls short (Q6).
- A smoother release process than cross-building and signing on one Linux machine (D37).
