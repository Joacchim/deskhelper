---
record_slug: 772cce07-318a-4bc1-b957-c58cf783fdfa
---

# Overview

deskhelper is a Windows 11 program that guides a person who does not master their computer, step by step, by voice and with a box drawn around what to click. It never acts itself: the person performs every action, and the program checks each one against the live screen.

## Architecture

```mermaid
flowchart LR
    person([Person])
    subgraph dh[deskhelper]
        Panel
        Guide
        Checks[Observer, Step Checker,<br/>Safety Gate, Redactor]
        Overlay
        ModelGateway[Model Gateway]
        Stores
    end
    apps[Windows and apps]
    provider[(Person's AI provider)]
    person <--> Panel
    person -- acts on --> apps
    Panel <--> Guide
    Guide <--> Checks
    Checks -- reads --> apps
    Overlay -. box over .-> apps
    Guide --> Overlay
    Guide <--> ModelGateway
    ModelGateway --> provider
    Guide <--> Stores
```

Caption: the model proposes, local components check, and only the person acts. **Every step the person sees has passed the local checks.**

- **The person** talks to a distinct, large panel, and acts on their own apps.
- **The Guide** runs the session:
  - up to 3 questions to find the real goal, then a restatement the person confirms;
  - a route to the goal, preferring routes on the PC;
  - one step at a time.
- **Routes:**
  - A route that reached its goal before is replayed.
  - Otherwise the model plans the route, then picks each step's target on the live screen.
  - A route that keeps failing gives way to another, possibly off the PC (phone, call, helper).
- **Local checks before every step:**
  - the target is visible, enabled and of the expected type;
  - fixed safety rules hold, which the model cannot override.
- **Local checks after every step:** the screen changed as expected.
- **Privacy:**
  - Screenshots leave the PC only with every editable area blacked out; the person may unmask one area for one step.
  - deskhelper gives no guarantee about what a provider does with what it receives (D32).
  - No component reads what is typed in a field.
- **The model** comes from an OpenAI-compatible provider the person holds a key for. One provider is active, and Blade is always offered.
- **Installation:**
  - The program installs once per PC with the right to read administrator windows.
  - It updates itself from GitHub Releases, and its signing key can be rotated by update.

## Safety in one view

- **The guide never prevents a mistake; it warns before it.** A warned step is shown only if the person says to go on.
- **Warnings:**
  - remote-access tools nobody registered asked for;
  - gift cards or cryptocurrency;
  - calling a number shown on screen;
  - paying when the goal is not a payment.
- **Administrator steps:**
  - only explained when the confirmed plan announced them;
  - checked against the goal when unexpected.
- **Installs:**
  - only explained when the program is verified (Store, winget catalogue, or the expected publisher's signature);
  - announced as unconfirmed otherwise.
- **Helpers** are suggested, never contacted.

## Added, moved, removed

- **Added:** the whole product. Nothing exists before it apart from the feasibility spike in `spike/`, which proved:
  - finding targets on the web and in Settings;
  - the click-through box at 175 % and 100 % scaling;
  - confirming a step from the screen;
  - blacking out text boxes.
- **Moved:** the spike's Python mechanisms move to Rust components (D2), keeping its lessons (D14, D15, D20).
- **Removed:** nothing.

## How the delivery runs

- **M1** installs and self-updates, guiding nothing yet. It is the last version anyone installs by hand.
- **M2** proves the screen side on hand-written test scenarios, on the pilot PC only.
- **M3** brings the model, voice, redaction and safety rules together. It is the first real help for the group.
- **M4** remembers routes, switches routes and resumes; **M5** exports and imports remembered routes.
- **Each milestone:**
  - ships first as a release candidate to the pilot PC;
  - reaches the group as a final release once it passes there.

## Open questions

- **Q6** — Is Windows' French speech recognition good enough for the reference tasks, or is provider speech needed for v1? Decided by the M3 pilot runs.
- **Q7** — How do we make the self-signed trust safer later: a bought certificate, a signing key on a hardware token, or a certificate restricted to deskhelper? Decided by cost against the risk of a stolen key; key rotation (D30) applies whatever the answer.
