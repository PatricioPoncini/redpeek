# redpeek

A lightweight terminal UI for Redis. You get the visual overview of RedisInsight and the
speed of `redis-cli` in a single small binary, and you don't have to memorize
`SCAN`/`HGETALL`/`ZRANGE … WITHSCORES` just to see what is in a key.

```
 redpeek  local · 127.0.0.1:6379 · db0 · 1,234 keys
╭ Keys 1,234 ─────────────────╮╭ user:1 HASH · TTL no expiry · 184 B · 4 items ──────╮
│ ▸ bulk (200)                ││ name       │ User 1                                │
│ ▾ config (3)                ││ email      │ user1@example.com                     │
│   STR  config:app:name      ││ plan       │ free                                  │
│   STR  config:feature-flags ││ created_at │ 2026-02-11                            │
│ ▾ user (26)                 ││                                                    │
│   HASH user:1               ││                                                    │
│   HASH user:2               ││                                                    │
╰─ / usr ─────────────────────╯╰────────────────────────────────────────────────────╯
 j/k move · enter open · / filter · : console · d del · e edit · t ttl · ? help · q quit
```

## Features

- **Key tree.** Keys are grouped by `:` (configurable) into folders with counts. Loading uses incremental `SCAN` in the background, never `KEYS *`, so big keyspaces don't freeze the UI or the server.
- **Search.** `/` fuzzy-filters the loaded keys. A glob like `user:*` is sent to the server as `SCAN MATCH`.
- **Value viewer by type.** Strings, with JSON pretty-printed and highlighted. Hashes as a field/value table, lists with indexes, sets, sorted sets with scores, streams, and RedisJSON. Big collections are paged: press `m` to load more.
- **Metadata at a glance.** Type, TTL, memory usage and length.
- **Basic editing.** Delete with confirmation, edit a string (its TTL is kept), set or remove a TTL, and rename (never overwrites an existing key).
- **Embedded console.** `:` runs any Redis command, with history, tab completion and redis-cli style output.
- **Profiles.** Keep local, staging and prod in a config file, switch with `p`, and change database with `0`–`9`.
- **Read-only mode.** `--readonly` or `readonly = true` on a profile blocks every write, including console commands.

## Install

Requires Rust ≥ 1.80 (`brew install rustup && rustup-init`).

```sh
git clone <this repo> && cd redpeek
cargo install --path . --locked     # installs `redpeek` into ~/.cargo/bin
```

## Usage

```sh
redpeek                                   # default profile, or redis://127.0.0.1:6379
redpeek -u redis://:pass@host:6379/2      # explicit URL (rediss:// for TLS)
redpeek -p prod                           # a profile from the config file
redpeek -n 3 --readonly                   # db 3, writes blocked
redpeek --help
```

### Keys

| Key | Action |
|---|---|
| `j` `k` / `↑` `↓` | move (or scroll the value pane) |
| `enter` | toggle folder · open key |
| `l` `h` / `→` `←` | expand · collapse / go to parent |
| `g` `G`, `ctrl-d` `ctrl-u` | top/bottom, page down/up |
| `tab` | switch keys ⇄ value pane |
| `/` | filter (fuzzy, or `pattern*` for server-side MATCH) |
| `esc` | clear filter / pattern |
| `r` | rescan (reconnects if the connection failed) |
| `m` | load more items of a big collection |
| `e` · `t` · `R` · `d` | edit string · TTL · rename · delete |
| `0`–`9` | switch database |
| `p` | connection profiles |
| `:` | console |
| `?` | help overlay |
| `q` / `ctrl-c` | quit |

## Configuration

`~/.config/redpeek/config.toml` (respects `$XDG_CONFIG_HOME`, or override it with `--config`).
See [`config.example.toml`](config.example.toml):

```toml
default_profile = "local"
separator = ":"
scan_count = 500

[profiles.local]
url = "redis://127.0.0.1:6379"

[profiles.prod]
url = "rediss://default:password@prod.example.com:6380"
readonly = true
```

Console history is stored next to it in `history`.

## Development

```sh
make redis-up       # Redis 7 via docker compose
make seed           # sample data of every type in db0 (make seed-bulk adds 100k keys)
make seed-demo      # realistic shop app in db1 + viewer edge cases in db2
make seed-reset     # wipe the dev Redis and load everything again
make run            # cargo run against localhost
make test           # unit tests
make test-integration
make lint           # rustfmt + clippy -D warnings
make help           # everything else
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the architecture overview.

## Roadmap

- Server info panel (memory, clients, ops/sec sparklines)
- Edit hash fields, list items and set/zset members inline
- Cluster and Sentinel support
- Live `MONITOR` / pub-sub viewer
- Export keys to JSON

## License

[MIT](LICENSE)
