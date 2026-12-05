# Contributing

## Setup

```sh
rustup toolchain install stable   # rust-toolchain.toml pins stable + rustfmt + clippy
make redis-up                     # Redis 7 in docker
make seed                         # sample data of every type
make run
```

## Before opening a PR

```sh
make check   # fmt --check, clippy -D warnings, unit + integration tests
```

Integration tests only run when `REDPEEK_TEST_URL` is set; `make test-integration`
points them at db 15 of the docker Redis and they clean up after themselves.

## Architecture

| Module | Responsibility |
|---|---|
| `db/` | Talks to Redis. No UI types. `client.rs` has every command, `types.rs` the data model, `format.rs` text rendering of replies. |
| `tree.rs` | Groups keys into a collapsible tree. Pure, unit-tested. |
| `console.rs` | Argument parsing, history, completion, read-only/blocked command lists. |
| `input.rs` | Single-line text input used by the filter, console and popups. |
| `app.rs` | All state and the operations that change it. Redis calls are spawned as tokio tasks and report back with a `Msg`; generation counters drop stale replies. |
| `keymap.rs` | Key press → `App` method, per mode. |
| `ui/` | Rendering only. One file per screen region. |

Guidelines:
- The UI never awaits Redis. New features add a `Msg` variant and spawn a task.
- Anything that writes must go through `App::guard_write` (read-only mode).
- Keep logic out of `ui/` so it can be unit-tested.

## Commits

Use [Conventional Commits](https://www.conventionalcommits.org/) (`feat:`, `fix:`, `docs:`…)
and add an entry to `CHANGELOG.md` under *Unreleased*.
