<p align="center">
  <img src="assets/logo.png" width="200" alt="redpeek logo: a red crab spy with a fedora, sunglasses and a magnifying glass, peeking out of a stack of database layers">
</p>

<h1 align="center">redpeek</h1>

<p align="center">
  <b>Peek inside Redis without memorizing a single command.</b><br>
  A lightweight terminal UI with the visual overview of RedisInsight and the speed of <code>redis-cli</code>, in one small binary.
</p>

<p align="center">
  <img src="assets/demo.gif" alt="redpeek demo: browsing the key tree, JSON values, fuzzy search, switching databases and the built-in console">
</p>

## Features

- **Key tree.** Keys are grouped by `:` (configurable) into folders with counts. Loading uses incremental `SCAN` in the background, never `KEYS *`, so big keyspaces don't freeze the UI or the server.
- **Search.** `/` fuzzy-filters the loaded keys. A glob like `user:*` is sent to the server as `SCAN MATCH`.
- **Value viewer by type.** Strings, with JSON pretty-printed and highlighted. Hashes as a field/value table, lists with indexes, sets, sorted sets with scores, streams, and RedisJSON. Big collections are paged: press `m` to load more.
- **Metadata at a glance.** Type, TTL, memory usage and length.
- **Basic editing.** Delete with confirmation, edit a string (its TTL is kept), set or remove a TTL, and rename (never overwrites an existing key).
- **Learn Redis as you click.** A bar shows the exact `redis-cli` command behind every action (`HGETALL user:1`, `LRANGE queue 100 199`, `EXPIRE k 300`…), with the TTL/length/memory commands next to it. `y` copies it, `C` opens it in the console to tweak and run. No other Redis TUI does this.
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
redpeek -u redis://:pass@host:6379/2      # explicit URL
redpeek -u rediss://user:pass@host:6380   # TLS (system root certificates)
redpeek -u 'rediss://host:6380/#insecure' # TLS with a self-signed certificate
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
| `c` · `y` · `C` | show/hide the redis-cli bar · copy its command · edit it in the console |
| `?` | help overlay |
| `q` / `ctrl-c` | quit |

## Configuration

`~/.config/redpeek/config.toml` (respects `$XDG_CONFIG_HOME`, or override it with `--config`).
See [`config.example.toml`](config.example.toml):

```toml
default_profile = "local"
separator = ":"
scan_count = 500
show_commands = true   # the redis-cli bar (toggle with c)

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
