//! "Command peek": the redis-cli command equivalent to what the UI just did.
//!
//! Every action shows the command you would type yourself, so the tool also
//! teaches Redis instead of hiding it. Pure functions, unit-tested.

use redis::{ConnectionAddr, IntoConnectionInfo};

use crate::db::{Cursor, KeyType, LoadedValue, PAGE_SIZE};

/// The command line(s) shown in the peek bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peek {
    /// The main command, ready to paste into redis-cli.
    pub command: String,
    /// Related commands behind the metadata on screen (TTL, length, memory).
    pub related: Vec<String>,
}

impl Peek {
    pub fn new(command: String) -> Self {
        Self {
            command,
            related: Vec::new(),
        }
    }

    fn with_related(mut self, related: Vec<String>) -> Self {
        self.related = related;
        self
    }
}

/// Formats arguments the way redis-cli accepts them: bare when safe, otherwise
/// double-quoted with `\"`, `\\`, `\n`, `\r`, `\t` and `\xHH` escapes.
pub fn command_line<S: AsRef<str>>(args: &[S]) -> String {
    args.iter()
        .map(|a| quote(a.as_ref()))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn quote(arg: &str) -> String {
    let safe = !arg.is_empty()
        && arg
            .chars()
            .all(|c| !c.is_whitespace() && !c.is_control() && !matches!(c, '"' | '\'' | '\\'));
    if safe {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    for c in arg.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `redis-cli` invocation that opens the same connection. Never prints a
/// password: `--askpass` makes redis-cli prompt for it.
pub fn connect(url: &str, db: i64) -> Peek {
    let mut args: Vec<String> = vec!["redis-cli".into()];
    if let Ok(info) = url.into_connection_info() {
        match &info.addr {
            ConnectionAddr::Tcp(host, port) => {
                args.extend(["-h".into(), host.clone(), "-p".into(), port.to_string()]);
            }
            ConnectionAddr::TcpTls {
                host,
                port,
                insecure,
                ..
            } => {
                args.extend(["-h".into(), host.clone(), "-p".into(), port.to_string()]);
                args.push("--tls".into());
                if *insecure {
                    args.push("--insecure".into());
                }
            }
            ConnectionAddr::Unix(path) => {
                args.extend(["-s".into(), path.display().to_string()]);
            }
        }
        if let Some(user) = &info.redis.username {
            args.extend(["--user".into(), user.clone()]);
        }
        if info.redis.password.is_some() {
            args.push("--askpass".into());
        }
    }
    if db != 0 {
        args.extend(["-n".into(), db.to_string()]);
    }
    Peek::new(command_line(&args))
}

pub fn select(db: i64) -> Peek {
    Peek::new(command_line(&["SELECT", &db.to_string()]))
}

pub fn scan(pattern: &str, count: usize) -> Peek {
    let count = count.to_string();
    let mut args = vec!["SCAN", "0"];
    if pattern != "*" {
        args.extend(["MATCH", pattern]);
    }
    args.extend(["COUNT", &count]);
    Peek::new(command_line(&args)).with_related(vec!["DBSIZE".into()])
}

/// The command to read a whole value when it fits in one page, otherwise the
/// paged command that was actually sent; plus the metadata commands.
pub fn value(v: &LoadedValue) -> Peek {
    let key = v.key.as_str();
    let paged = v.next.is_some();
    let command = match v.ktype {
        KeyType::String => command_line(&["GET", key]),
        KeyType::Json => command_line(&["JSON.GET", key]),
        KeyType::Hash if !paged => command_line(&["HGETALL", key]),
        KeyType::Set if !paged => command_line(&["SMEMBERS", key]),
        KeyType::List if !paged => command_line(&["LRANGE", key, "0", "-1"]),
        KeyType::ZSet if !paged => command_line(&["ZRANGE", key, "0", "-1", "WITHSCORES"]),
        KeyType::Stream if !paged => command_line(&["XRANGE", key, "-", "+"]),
        KeyType::None => command_line(&["EXISTS", key]),
        KeyType::Other => command_line(&["TYPE", key]),
        ktype => page(key, ktype, None),
    };
    let mut related = vec![command_line(&["TTL", key])];
    if let Some(len) = v.ktype.length_command() {
        related.push(command_line(&[len, key]));
    }
    if v.ktype != KeyType::None {
        related.push(command_line(&["MEMORY", "USAGE", key]));
    }
    Peek::new(command).with_related(related)
}

/// The exact command used to fetch one page of a collection.
pub fn page(key: &str, ktype: KeyType, cursor: Option<&Cursor>) -> String {
    let size = PAGE_SIZE.to_string();
    let offset = match cursor {
        Some(Cursor::Offset(off)) => *off,
        _ => 0,
    };
    let scan_pos = match cursor {
        Some(Cursor::Scan(pos)) => pos.to_string(),
        _ => "0".into(),
    };
    let (start, stop) = (offset.to_string(), (offset + PAGE_SIZE - 1).to_string());
    match ktype {
        KeyType::Hash => command_line(&["HSCAN", key, &scan_pos, "COUNT", &size]),
        KeyType::Set => command_line(&["SSCAN", key, &scan_pos, "COUNT", &size]),
        KeyType::List => command_line(&["LRANGE", key, &start, &stop]),
        KeyType::ZSet => command_line(&["ZRANGE", key, &start, &stop, "WITHSCORES"]),
        KeyType::Stream => {
            let from = match cursor {
                Some(Cursor::After(id)) => format!("({id}"),
                _ => "-".into(),
            };
            command_line(&["XRANGE", key, &from, "+", "COUNT", &size])
        }
        KeyType::String => command_line(&["GET", key]),
        KeyType::Json => command_line(&["JSON.GET", key]),
        KeyType::None | KeyType::Other => command_line(&["TYPE", key]),
    }
}

pub fn set_string(key: &str, value: &str) -> Peek {
    Peek::new(command_line(&["SET", key, value, "KEEPTTL"]))
}

pub fn set_ttl(key: &str, seconds: Option<i64>) -> Peek {
    match seconds {
        Some(s) => Peek::new(command_line(&["EXPIRE", key, &s.to_string()])),
        None => Peek::new(command_line(&["PERSIST", key])),
    }
}

pub fn rename(from: &str, to: &str) -> Peek {
    Peek::new(command_line(&["RENAMENX", from, to]))
}

pub fn delete(key: &str) -> Peek {
    Peek::new(command_line(&["DEL", key]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::ValueData;

    fn loaded(key: &str, ktype: KeyType, next: Option<Cursor>) -> LoadedValue {
        LoadedValue {
            key: key.into(),
            ktype,
            ttl_ms: -1,
            memory: None,
            length: None,
            data: ValueData::Missing,
            next,
        }
    }

    #[test]
    fn quotes_like_redis_cli() {
        assert_eq!(quote("user:1"), "user:1");
        assert_eq!(quote(""), "\"\"");
        assert_eq!(quote("key with spaces"), "\"key with spaces\"");
        assert_eq!(quote("say \"hi\""), "\"say \\\"hi\\\"\"");
        assert_eq!(quote("a\nb\\c"), "\"a\\nb\\\\c\"");
        assert_eq!(quote("\u{0}x"), "\"\\x00x\"");
        assert_eq!(quote("ñandú🚀"), "ñandú🚀");
    }

    #[test]
    fn small_collections_use_the_simple_command() {
        let p = value(&loaded("user:1", KeyType::Hash, None));
        assert_eq!(p.command, "HGETALL user:1");
        assert_eq!(
            p.related,
            ["TTL user:1", "HLEN user:1", "MEMORY USAGE user:1"]
        );
        assert_eq!(
            value(&loaded("z", KeyType::ZSet, None)).command,
            "ZRANGE z 0 -1 WITHSCORES"
        );
        assert_eq!(value(&loaded("s", KeyType::String, None)).command, "GET s");
    }

    #[test]
    fn big_collections_show_the_paged_command() {
        let p = value(&loaded("q", KeyType::List, Some(Cursor::Offset(100))));
        assert_eq!(p.command, "LRANGE q 0 99");
        assert_eq!(
            page("q", KeyType::List, Some(&Cursor::Offset(100))),
            "LRANGE q 100 199"
        );
        assert_eq!(
            page("h", KeyType::Hash, Some(&Cursor::Scan(42))),
            "HSCAN h 42 COUNT 100"
        );
        assert_eq!(
            page("e", KeyType::Stream, Some(&Cursor::After("1-0".into()))),
            "XRANGE e (1-0 + COUNT 100"
        );
    }

    #[test]
    fn scan_omits_match_for_everything() {
        assert_eq!(scan("*", 500).command, "SCAN 0 COUNT 500");
        assert_eq!(scan("user:*", 500).command, "SCAN 0 MATCH user:* COUNT 500");
    }

    #[test]
    fn connect_never_leaks_the_password() {
        assert_eq!(
            connect("redis://127.0.0.1:6379", 0).command,
            "redis-cli -h 127.0.0.1 -p 6379"
        );
        let p = connect("rediss://admin:s3cret@cache.example.com:6380", 2);
        assert_eq!(
            p.command,
            "redis-cli -h cache.example.com -p 6380 --tls --user admin --askpass -n 2"
        );
        assert!(!p.command.contains("s3cret"));
    }

    #[test]
    fn round_trips_through_the_console_parser() {
        let tricky = [
            "plain",
            "with space",
            "say \"hi\"",
            "back\\slash",
            "multi\nline\ttab",
            "",
            "ñandú 🚀",
            "nul\u{0}bell\u{7}",
        ];
        for arg in tricky {
            let line = command_line(&["SET", "k", arg]);
            let parsed = crate::console::parse_args(&line).expect("parses");
            assert_eq!(parsed, ["SET", "k", arg], "line: {line}");
        }
    }

    #[test]
    fn writes() {
        assert_eq!(set_string("k", "a b").command, "SET k \"a b\" KEEPTTL");
        assert_eq!(set_ttl("k", Some(60)).command, "EXPIRE k 60");
        assert_eq!(set_ttl("k", None).command, "PERSIST k");
        assert_eq!(rename("a", "b").command, "RENAMENX a b");
        assert_eq!(delete("k").command, "DEL k");
    }
}
