# M4 The guide remembers what worked and switches routes when one fails

A route that reached its goal is kept on the PC and replayed next time; a failed route ranks lower and the next one is offered; an interrupted task resumes from the log.

Delivers F11, F14, F15, F29, F30.

## Deliverables

### Core crates

- **`dh-types`:**
  - `LearnedStep.plan_step`: the `PlanStep` the step came from, optional, so a replayed administrator or install step keeps its D25 and D26 facts and a learned step that no longer matches falls back to a proposed step;
  - `LogEntry.goal_kind`: optional, written on `goal` entries, so a resumed session knows its goal kind;
  - `LearnedRoute::score()`: `(successes + 1) / (successes + failures + 2)`; a failure lowers the score and never removes the route (F14).
- **`dh-store`:** `RouteStore` on `routes.json`:
  - `best(goal_kind) -> Vec<LearnedRoute>`, ordered by score, then by fewer failures, then by `route_id`;
  - `record_success(route)`: merges by `(goal_kind, route_id)`, adds one success and replaces the steps;
  - `record_failure(goal_kind, route_id, today)`: adds one failure and sets `last_failure_at`; a route not stored is ignored.
- **`dh-store`:**
  - `SessionLog::unfinished() -> Option<Unfinished>`: the newest session of the two newest day files that has a `goal` and no `session_end`, with its goal, goal kind, last `route_id` and the number of steps done on that route;
  - `SessionLog::entries(session) -> Vec<LogEntry>`: one session's entries, for the helper summary (D45).
- **`dh-guide`:**
  - `ChoosingRoute` asks the RouteStore first (`FindRoutes`); a learned route is replayed before the model is asked for routes;
  - a learned step whose target is refused 3 times falls back to a proposed step for its `plan_step`, when it has one, else fails the route (D19);
  - a failed learned route records its failure and the next learned route, then the model's routes, are offered (F11);
  - every step reached, confirmed or answered "yes, it worked", is kept, so the saved route has no gap;
  - `OfferingResume`: on the help button, the Guide asks for the unfinished session (`FindUnfinished`); a yes resumes its goal on the same route from the next step when that route is learned, else plans from the current screen; a no closes the old session with `session_end` `resume_declined`;
  - the end of a session (D45): `Done` waits for `thanks_done`; `Blocked`, after no route left or the model unreachable, offers « Réessayer », « Abandonner » and the helper button; `HelperSummary` shows the summary and opens the draft through `MailDraft`, or starts the sending session;
  - the model unreachable while guiding blocks the session; a malformed reply still counts as a refused proposal (D19).
- **`dh-ports`:** `MailDraft`, with `RecordingDrafts`; `Captions` offers buttons and closes the panel.
- **`dh-types`:** `Helper.email`, optional; `Button` moves here, so the panel and the Guide share it.
- **`dh-guide` summary:** the helper summary from a session's log entries, and its PDF, written with `pdf-writer`.

### Windows crates

- **`dh-win-system`:** `MailDraft` on Simple MAPI `MAPISendMailW` with `MAPI_DIALOG`; `NoMailProgram` when no MAPI client is registered.

## Steady state

```mermaid
sequenceDiagram
    actor P as Person
    participant G as Guide
    participant R as RouteStore
    participant M as Model Gateway
    P->>G: goal confirmed
    G->>R: best(goal_kind)
    alt learned route
        R-->>G: routes by score
        G->>P: replay the best route's steps
    else none
        G->>M: routes, plan, steps
    end
    alt goal reached
        G->>R: record_success(route)
    else route failed (D19)
        G->>R: record_failure(goal_kind, route_id)
        G->>P: next learned route, then the model's routes
    end
```

## Exit criteria

- T1: a session that reached its goal saves a route, and the next session for the same goal kind replays it without asking the model for routes or a plan.
- T1: a learned route that fails records one failure, ranks below a route that never failed, and is still offered when it is the only one.
- T1: a session interrupted after step 1 is offered on the next help press; yes resumes at step 2 against the live screen, no is never offered again.
- T1: `routes.json` holds no field value: the stored steps hold only sentences, selectors and expectations.
- T1: a reached goal waits for `thanks_done`; no route left and the model unreachable wait in `Blocked`; each of its three buttons leads where D45 says; retrying keeps the confirmed steps.
- T1: the helper summary and its PDF hold the goal, the routes tried and where each stopped, and no field value; with `NoMailProgram`, the stuck session is offered for resume after the sending session ends.
- On the pilot PC: the helper button opens a draft with the PDF attached in the installed mail program.
- On the pilot PC: paying the test bill a second time uses the learned route.

## Delivery surface

- **Deployable units:** the deskhelper installer, `v0.4.0-rc.N` on `pilot`, then `v0.4.0` on `group`.
- **Prerequisite resources:** none.
- **Enablement:** none; learning starts with the first goal reached.
- **Activation order:** pilot release candidate, the reference tasks pass twice, then the final release from the same commit.
- **Migration:** n/a, `routes.json` is new; log lines without `goal_kind` read as before.
- **Manual ops:** none.
- **First real exercise:** you pay the test bill twice; the second time replays.
- **Validation:** T1 above.
- **Test tooling:** `FakeScreen`, `ScriptedModel`, a temporary folder for the stores.
- **Diagnosability:** the log's `route_chosen` line says whether the route was learned or proposed.
- **Runbook:** `docs/release.md`, unchanged.
- **Rollback:** a later release; older versions ignore `routes.json` per D38.

## Persisted entities

| Entity | Questions |
|---|---|
| Helper summary PDF | **Creation:** the Guide runner, on the helper button, in `Documents\deskhelper\`, one file per session. **Expiry:** none; the person's own document. **Re-entry:** a second press replaces the session's file. **Weight:** one small file per press. **Cascade:** none. **Race:** one process (D16). |
| `routes.json` | **Creation:** the RouteStore, on a goal reached, written by the Guide runner, sole writer. **Expiry:** none; a failing route sinks in rank (F14). **Re-entry:** `record_success` merges by `(goal_kind, route_id)`. **Weight:** one entry per goal kind and route. **Cascade:** none. **Race:** one process (D16); written whole and atomically. |
