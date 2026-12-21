# Feasibility test

Throwaway test of what the guide depends on, before any design commits to it. It never clicks or
types; it draws a box, you click.

## Prerequisites

- A Windows 11 PC, with Edge.
- [uv](https://docs.astral.sh/uv/): `winget install --id=astral-sh.uv -e`, then open a new
  PowerShell window.

## Setup

From the folder holding `spike\`, in a normal (non-administrator) PowerShell:

```powershell
uv venv --python 3.12
uv pip install uiautomation mss pillow
.venv\Scripts\python -c "import tkinter, uiautomation, mss, PIL; print('setup ok')"
```

When the last line fails on `tkinter`, install Python 3.12 from python.org (keep "tcl/tk" ticked)
and redo the setup with `uv venv --python C:\Path\To\python.exe`.

Commands below run as `.venv\Scripts\python spike\feasibility.py <subcommand> ...`. Results are
appended to `spike\out\results.jsonl`. Each `guide` run ends with a y/n question in the console.

## Finding target names

Element names are localised. When a name below does not match your Windows language, bring the
window to the front within 5 s of running:

```powershell
.venv\Scripts\python spike\feasibility.py dump
```

## The checks

| # | Question | Pass when |
|---|---|---|
| 1 | Is the target found, with its position and enabled/visible state? | `found` true, `find_ms` under 2000 |
| 2 | Does the box sit exactly on it, at 100 %, 125 % and 150 % scaling and on a second screen? | `box_on_target` true in every case |
| 3 | Is the outcome of your click noticed? | `after_check_detected` true, `poll_search_ms_max` under 500 |
| 4 | Is every text field blacked out in a screenshot, password shown or not? | the PNG shows every text box black, the rest visible; `unreadable_elements` is 0 |
| 4b | Does a password field keep its identity once revealed? | `same_runtime_id` or `same_automation_id` true for the field |
| 5 | Does the box disappear while the target is covered, and come back with it? | box gone while another window covers Edge, back when Edge is in front; `hidden_events` counts each disappearance |

### 1–3 on a web page

```powershell
.venv\Scripts\python spike\feasibility.py guide --label web-continue --launch-edge spike\testpage\bill.html --window "Pay your bill" --name Continue --type ButtonControl --expect-name "Payment summary"
.venv\Scripts\python spike\feasibility.py guide --label web-link --window "Pay your bill" --name "Forgot your password?" --type HyperlinkControl --wait 30
```

During `web-link`, put another window over Edge, then bring Edge back (check 5).

Repeat `web-continue` (reload the page first) at each display scale (Settings › System › Display
› Scale), and once with Edge on the second screen. Put the scale in `--label`, e.g.
`web-continue-150`.

### 1–3 in Windows Settings

Close Settings first. Names below are for French Windows 11; confirm them, and the left-menu
item's control type, with `dump`.

```powershell
.venv\Scripts\python spike\feasibility.py guide --label settings-system --launch ms-settings: --window "^Paramètres$" --name "Système" --type ListItemControl --expect-name "Écran"
```

### 4: text field redaction

Open the test page, type made-up text in both fields, run this, then bring Edge to the front
within 5 s. Repeat on a login page with the password revealed:

```powershell
.venv\Scripts\python spike\feasibility.py redact
```

### 4b: password field identity

On a login page with a "show password" button, type made-up text, run this and bring the page to
the front within 5 s; when asked, click "show password", come back and press Enter:

```powershell
.venv\Scripts\python spike\feasibility.py track
```

### The real case

Open the water provider's login page in Edge, type nothing, and run `dump` on it. Check that
the login form's fields and buttons appear in the list.

## Sending results back

Send `spike\out\results.jsonl` and the `dump` file of the real site. Look at each
`redacted-*.png` yourself before sharing it.
