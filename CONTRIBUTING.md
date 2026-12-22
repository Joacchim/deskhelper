# Contributing

- Run `cargo xtask gate` before every commit; CI runs the same gate on Linux and the core tests on Windows.
- Core crates never call Windows: a new outside capability is a trait in `dh-ports` with a fake, and its Windows adapter lives in a `dh-win-*` crate.
- `unwrap` and `expect` are denied outside tests. Each crate has one `Error` enum in `src/error.rs`.
- `src/lib.rs` opens with at most 3 lines saying what the crate does and what it does not do.
- Test expectations come from fixtures in `tests/fixtures/` or are built in the test, never from the code under test.
- Diagnostics never hold a field value, a screenshot, a key or what the person said.
- Commit subjects follow `<type>(<scope>): <one-liner>`; the body says why.

## Test tiers

| Tier | What | Where |
|---|---|---|
| T1 | Core crates against the fakes. | Linux and Windows CI |
| T2 | Recorded screens replayed by `FakeScreen`. | Linux CI |
| T3 | Windows adapters against `dh-testapp`, install and update with a test certificate. | Windows CI |
| T4 | Scenarios and reference tasks on the pilot PC. | By hand, per milestone |
