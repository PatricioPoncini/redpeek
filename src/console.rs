//! Console helpers: argument parsing, history, completion and command safety.

use std::fs;
use std::path::PathBuf;

const HISTORY_LIMIT: usize = 500;

/// Splits a command line like `redis-cli` does: spaces separate arguments,
/// `"double"` quotes support escapes and `'single'` quotes are literal.
pub fn parse_args(line: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut chars = line.chars();

    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                in_token = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some('n') => current.push('\n'),
                            Some('r') => current.push('\r'),
                            Some('t') => current.push('\t'),
                            Some('x') => {
                                let hex: String = chars.clone().take(2).collect();
                                match u8::from_str_radix(&hex, 16) {
                                    Ok(byte) if hex.len() == 2 => {
                                        current.push(char::from(byte));
                                        chars.nth(1);
                                    }
                                    _ => current.push('x'),
                                }
                            }
                            Some(other) => current.push(other),
                            None => return Err("unbalanced quotes".into()),
                        },
                        Some(other) => current.push(other),
                        None => return Err("unbalanced quotes".into()),
                    }
                }
            }
            '\'' => {
                in_token = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(other) => current.push(other),
                        None => return Err("unbalanced quotes".into()),
                    }
                }
            }
            c if c.is_whitespace() => {
                if in_token {
                    args.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            c => {
                in_token = true;
                current.push(c);
            }
        }
    }
    if in_token {
        args.push(current);
    }
    Ok(args)
}

/// Persistent, navigable command history.
#[derive(Debug, Default)]
pub struct History {
    entries: Vec<String>,
    position: Option<usize>,
    path: Option<PathBuf>,
}

impl History {
    /// Loads the history from `path` (missing or unreadable files start empty).
    pub fn load(path: Option<PathBuf>) -> Self {
        let entries = path
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .map(|text| text.lines().map(str::to_string).collect())
            .unwrap_or_default();
        Self {
            entries,
            position: None,
            path,
        }
    }

    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    pub fn push(&mut self, line: &str) {
        self.position = None;
        if line.trim().is_empty() || self.entries.last().is_some_and(|last| last == line) {
            return;
        }
        self.entries.push(line.to_string());
        if self.entries.len() > HISTORY_LIMIT {
            self.entries.remove(0);
        }
    }

    /// Older entry (arrow up).
    pub fn older(&mut self) -> Option<&str> {
        if self.entries.is_empty() {
            return None;
        }
        let pos = match self.position {
            Some(pos) => pos.saturating_sub(1),
            None => self.entries.len() - 1,
        };
        self.position = Some(pos);
        self.entries.get(pos).map(String::as_str)
    }

    /// Newer entry (arrow down). `None` means "back to an empty prompt".
    pub fn newer(&mut self) -> Option<&str> {
        let pos = self.position? + 1;
        if pos >= self.entries.len() {
            self.position = None;
            return None;
        }
        self.position = Some(pos);
        self.entries.get(pos).map(String::as_str)
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut text = self.entries.join("\n");
        text.push('\n');
        fs::write(path, text)
    }
}

/// Commands offered by tab completion.
pub const COMMANDS: &[&str] = &[
    "APPEND",
    "BITCOUNT",
    "DBSIZE",
    "DECR",
    "DECRBY",
    "DEL",
    "DUMP",
    "ECHO",
    "EXISTS",
    "EXPIRE",
    "EXPIREAT",
    "FLUSHDB",
    "GET",
    "GETDEL",
    "GETEX",
    "GETRANGE",
    "HDEL",
    "HEXISTS",
    "HGET",
    "HGETALL",
    "HINCRBY",
    "HKEYS",
    "HLEN",
    "HMGET",
    "HSCAN",
    "HSET",
    "HSETNX",
    "HSTRLEN",
    "HVALS",
    "INCR",
    "INCRBY",
    "INFO",
    "JSON.GET",
    "JSON.SET",
    "KEYS",
    "LINDEX",
    "LINSERT",
    "LLEN",
    "LPOP",
    "LPOS",
    "LPUSH",
    "LRANGE",
    "LREM",
    "LSET",
    "LTRIM",
    "MEMORY",
    "MGET",
    "MSET",
    "OBJECT",
    "PERSIST",
    "PEXPIRE",
    "PING",
    "PTTL",
    "RANDOMKEY",
    "RENAME",
    "RENAMENX",
    "RPOP",
    "RPUSH",
    "SADD",
    "SCAN",
    "SCARD",
    "SDIFF",
    "SELECT",
    "SET",
    "SETEX",
    "SETNX",
    "SINTER",
    "SISMEMBER",
    "SMEMBERS",
    "SMISMEMBER",
    "SPOP",
    "SRANDMEMBER",
    "SREM",
    "SSCAN",
    "STRLEN",
    "SUNION",
    "TIME",
    "TTL",
    "TYPE",
    "UNLINK",
    "XADD",
    "XDEL",
    "XINFO",
    "XLEN",
    "XRANGE",
    "XREVRANGE",
    "XTRIM",
    "ZADD",
    "ZCARD",
    "ZCOUNT",
    "ZINCRBY",
    "ZRANGE",
    "ZRANGEBYSCORE",
    "ZRANK",
    "ZREM",
    "ZREVRANGE",
    "ZREVRANK",
    "ZSCAN",
    "ZSCORE",
];

/// Completes the command name being typed (first word only).
pub fn complete(line: &str) -> Option<String> {
    if line.is_empty() || line.contains(char::is_whitespace) {
        return None;
    }
    let upper = line.to_uppercase();
    COMMANDS
        .iter()
        .find(|cmd| cmd.starts_with(&upper) && cmd.len() > upper.len())
        .map(|cmd| format!("{cmd} "))
}

/// Commands that never modify data, allowed in read-only mode.
const READ_ONLY: &[&str] = &[
    "BITCOUNT",
    "BITPOS",
    "DBSIZE",
    "DUMP",
    "ECHO",
    "EXISTS",
    "GEODIST",
    "GEOHASH",
    "GEOPOS",
    "GEOSEARCH",
    "GET",
    "GETBIT",
    "GETRANGE",
    "HEXISTS",
    "HGET",
    "HGETALL",
    "HKEYS",
    "HLEN",
    "HMGET",
    "HRANDFIELD",
    "HSCAN",
    "HSTRLEN",
    "HVALS",
    "INFO",
    "JSON.GET",
    "JSON.TYPE",
    "KEYS",
    "LASTSAVE",
    "LINDEX",
    "LLEN",
    "LOLWUT",
    "LPOS",
    "LRANGE",
    "MEMORY",
    "MGET",
    "OBJECT",
    "PFCOUNT",
    "PING",
    "PTTL",
    "RANDOMKEY",
    "ROLE",
    "SCAN",
    "SCARD",
    "SDIFF",
    "SINTER",
    "SISMEMBER",
    "SMEMBERS",
    "SMISMEMBER",
    "SRANDMEMBER",
    "SSCAN",
    "STRLEN",
    "SUNION",
    "TIME",
    "TTL",
    "TYPE",
    "XINFO",
    "XLEN",
    "XRANGE",
    "XREVRANGE",
    "ZCARD",
    "ZCOUNT",
    "ZLEXCOUNT",
    "ZMSCORE",
    "ZRANDMEMBER",
    "ZRANGE",
    "ZRANGEBYLEX",
    "ZRANGEBYSCORE",
    "ZRANK",
    "ZREVRANGE",
    "ZREVRANGEBYSCORE",
    "ZREVRANK",
    "ZSCAN",
    "ZSCORE",
];

pub fn is_read_only(command: &str) -> bool {
    READ_ONLY.contains(&command.to_uppercase().as_str())
}

/// Commands that would break the shared connection or the UI.
pub fn blocked_reason(command: &str) -> Option<&'static str> {
    match command.to_uppercase().as_str() {
        "SUBSCRIBE" | "PSUBSCRIBE" | "SSUBSCRIBE" | "MONITOR" => {
            Some("streaming commands are not supported in the console yet")
        }
        "QUIT" | "RESET" | "HELLO" | "AUTH" | "CLIENT" => {
            Some("connection-level commands are not allowed; use a profile instead")
        }
        "MULTI" | "EXEC" | "WATCH" | "DISCARD" => {
            Some("transactions are not supported on the shared connection")
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quotes_and_escapes() {
        assert_eq!(parse_args("GET  user:1").unwrap(), ["GET", "user:1"]);
        assert_eq!(
            parse_args(r#"SET k "hello world\n" 'raw \n'"#).unwrap(),
            ["SET", "k", "hello world\n", "raw \\n"]
        );
        assert_eq!(parse_args(r#"SET k """#).unwrap(), ["SET", "k", ""]);
        assert_eq!(parse_args("   ").unwrap(), Vec::<String>::new());
        assert!(parse_args(r#"GET "oops"#).is_err());
    }

    #[test]
    fn history_navigation() {
        let mut h = History::default();
        h.push("PING");
        h.push("GET a");
        h.push("GET a"); // consecutive duplicate ignored
        assert_eq!(h.entries().len(), 2);
        assert_eq!(h.older(), Some("GET a"));
        assert_eq!(h.older(), Some("PING"));
        assert_eq!(h.older(), Some("PING"));
        assert_eq!(h.newer(), Some("GET a"));
        assert_eq!(h.newer(), None);
    }

    #[test]
    fn history_persists() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("history");
        let mut h = History::load(Some(path.clone()));
        h.push("DBSIZE");
        h.save().unwrap();
        assert_eq!(History::load(Some(path)).entries(), ["DBSIZE"]);
    }

    #[test]
    fn completion() {
        assert_eq!(complete("hge").as_deref(), Some("HGET "));
        assert_eq!(complete("GET k"), None);
        assert_eq!(complete(""), None);
    }

    #[test]
    fn safety_lists() {
        assert!(is_read_only("hgetall"));
        assert!(!is_read_only("DEL"));
        assert!(!is_read_only("FLUSHALL"));
        assert!(blocked_reason("monitor").is_some());
        assert!(blocked_reason("GET").is_none());
    }
}
