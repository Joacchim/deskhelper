# M5 Remembered routes move between PCs by file

The person exports their learned routes to a file and imports a file from another household; nothing leaves the PC unless the person moves the file (D12).

Delivers F16.

## Deliverables

### Core crates

- **`dh-store`:**
  - `RouteStore::export(path)`: writes every learned route to `path` as a `RoutesFile`, the same shape as `routes.json`;
  - `RouteStore::import(path) -> ImportReport`: reads a `RoutesFile` of at most 1 MiB, refuses the whole file when it is newer than this program, has an unknown field, or holds a route that fails `LearnedRoute::validate`;
  - merging by `(goal_kind, route_id)`: an imported route that is not stored is added with its own score; a stored route is kept as it is, so the person's own experience wins;
  - `ImportReport { added, kept }`.

### Windows crates

- **`dh-app`, `dh-panel`:** the "Exporter mes chemins" and "Importer des chemins" buttons in settings, with the Windows save and open dialogs; the panel says how many routes were added.

## Steady state

The architecture's *Export and import learned routes* sequence holds; an imported route is replayed like any learned route (M4).

## Exit criteria

- T1: an exported file imports into an empty store with every route and its score unchanged.
- T1: a file with an unknown field, a route without steps, a newer `schema_version` or over 1 MiB is refused, and the store is unchanged.
- T1: importing a route already stored keeps the stored one and counts it in `kept`.
- On the pilot PC: routes exported on one PC replay on another.

## Delivery surface

- **Deployable units:** the deskhelper installer, `v0.5.0-rc.N` on `pilot`, then `v0.5.0` on `group`.
- **Prerequisite resources:** none.
- **Enablement:** none.
- **Activation order:** pilot release candidate, an export from one pilot PC imported on another, then the final release.
- **Migration:** n/a.
- **Manual ops:** none.
- **First real exercise:** you export the pilot PC's routes and import them on a second PC.
- **Validation:** T1 above.
- **Test tooling:** a temporary folder.
- **Diagnosability:** an import's outcome, added and kept counts, or the refusal reason, in the program's log.
- **Runbook:** `docs/release.md`, unchanged.
- **Rollback:** a later release; an older version ignores nothing new, since the file shape is `routes.json`'s.

## Persisted entities

| Entity | Questions |
|---|---|
| Exported routes file | **Creation:** the person, through export, at the place they choose. **Expiry:** the person's. **Re-entry:** export overwrites the chosen file. **Weight:** the size of `routes.json`. **Cascade:** none. **Race:** n/a, written once. |
