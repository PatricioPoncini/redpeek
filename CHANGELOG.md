# Changelog

All notable changes to this project are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added
- Key browser: non-blocking incremental `SCAN`, keys grouped into a collapsible tree by separator.
- Fuzzy filter (`/`) over loaded keys; glob patterns (`user:*`) become a server-side `SCAN MATCH`.
- Value viewer for string (with JSON pretty-print), hash, list, set, sorted set, stream and RedisJSON, with paging for big collections.
- Basic editing: delete, edit string (keeps TTL), set/remove TTL, rename (never overwrites).
- Embedded console (`:`) with history, tab completion and redis-cli style output.
- redis-cli bar: the command behind every action, with `c` (toggle), `y` (copy to clipboard) and `C` (edit in the console). `show_commands` config option.
- Console understands `\xHH` escapes inside double quotes, like redis-cli.
- TLS connections (`rediss://`, rustls with system roots; `#insecure` for self-signed certificates).
- Logo, demo GIF and `make demo-gif` to re-record it.
- Connection profiles in `~/.config/redpeek/config.toml`, database switching (`0-9`) and a read-only mode.
