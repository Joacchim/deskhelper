# Features

What deskhelper v1 does for a person who does not master their computer. Themes follow a help session from installation to its record. The weight says why a feature exists: `core` (the design has no point without it), `important`, `useful`.

## Setup

| ID | Feature | Weight | Note |
|---|---|---|---|
| F01 | The person installs deskhelper alone, from one installer. | core | Self-installation is the only operator model. |
| F02 | First run connects the person's own AI account through a scripted flow. | core | The model cannot guide its own connection, so this flow works without it. |
| F03 | First run builds the person's profile by conversation: devices, helpers with an optional email address, preferences. | important | The profile lists resources the guide may suggest, never credentials. |
| F04 | Updates install automatically, with no action from the person. | important | A self-installed product has no one else to update it. |

## Starting a session

| ID | Feature | Weight | Note |
|---|---|---|---|
| F05 | A session starts from an always-visible help button, the app icon, or a keyboard shortcut. | core | Several triggers, because the people who most need help struggle to find an app. |
| F06 | The guide speaks and listens in French, with every spoken sentence also shown as a caption. | core | Voice is the main channel. Captions cover noise and hearing loss. |

## Understanding the goal

| ID | Feature | Weight | Note |
|---|---|---|---|
| F07 | The guide asks for the real goal behind a request, in at most 3 questions. | core | "Access my account" becomes "pay the bill", which is what makes other routes possible. |
| F08 | Goal questions ask what the person wants to do, never their data. | important | No amounts, account numbers or passwords are asked for. |
| F09 | The guide restates the goal and waits for the person's confirmation before guiding. | important | A wrong goal wastes every step that follows. |

## Choosing a route

| ID | Feature | Weight | Note |
|---|---|---|---|
| F10 | The guide plans routes to the goal, preferring routes that stay on the PC. | core | A route is one way to reach the goal. Several may exist. |
| F11 | When a route keeps failing, the guide switches to another route to the same goal. | core | A broken provider website must not leave the person stuck. |
| F30 | When the guide cannot go on, the person chooses: retry the step where it stopped, give up, or ask a helper, with a summary ready to send them. | important | Retrying never redoes steps already confirmed. The person sends the summary; the guide prepares it. |
| F12 | A route may leave the PC: phone, phone call, post, or asking a helper from the profile. | core | Helpers are suggested resources, never a dependency. |
| F13 | The guide never contacts anyone; it only suggests that the person does. | core | No messages, calls or emails leave on the person's behalf. |
| F14 | A route that failed is ranked lower, not excluded, and may be offered again later. | important | A broken site can be fixed by its owner. |
| F15 | Routes that worked are remembered on the PC, without personal data, and preferred next time. | important | Learning stays on the PC. |
| F16 | Remembered routes can be exported to a file and imported on another PC. | useful | Sharing between households is done by hand. |

## Guiding a step

| ID | Feature | Weight | Note |
|---|---|---|---|
| F17 | Each step on the PC is shown by a box drawn around the exact target, with a spoken instruction. | core | The box lets clicks through to the target. |
| F18 | The guide never clicks, types or scrolls: the person performs every action. | core | Show, don't do. |
| F19 | Before pointing, the guide checks that the target exists, is visible, is enabled and has the expected type. | core | A name alone can match an invisible element. |
| F20 | When the target is hidden, the guide first guides the person to reveal it. | important | Bring the window forward, scroll, open a collapsed menu, or widen the window. |
| F21 | A step off the PC is explained by voice with an annotated picture on the PC, and the person confirms it is done. | important | The guide cannot see the phone. |

## Checking a step

| ID | Feature | Weight | Note |
|---|---|---|---|
| F22 | After the person acts, the guide confirms the step from what changed on a settled screen. | core | A page still loading can show the expected element by itself. |
| F23 | When no change is seen, the guide asks the person whether the step worked instead of waiting. | important | A missed check must not leave the person stuck on a step already done. |

## Privacy and safety

| ID | Feature | Weight | Note |
|---|---|---|---|
| F24 | Screenshots sent to the model have the inside of every text box blacked out. | core | Exceptions are added one at a time, as deliberate decisions. |
| F25 | The guide never stores or sends the contents of input fields. | core | It needs a field's position, label and whether it is filled, never its value. |
| F26 | The model sits behind a swappable interface, so where it runs can change without redesign. | important | A local model can replace the person's cloud account. |

## Session record

| ID | Feature | Weight | Note |
|---|---|---|---|
| F27 | A text log on the PC keeps each session's goal, routes and step outcomes. | important | No screenshots and no field contents are logged. |
| F28 | Log entries older than 30 days are deleted automatically. | important | History stays short-lived. |
| F29 | An interrupted task can be resumed from the log. | useful | For example, after a restart or a phone call. The latest unfinished task is offered, even after a later one that finished. |
