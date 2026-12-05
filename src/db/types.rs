//! Plain data types describing keys and their values.

/// The Redis data type of a key, as reported by `TYPE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyType {
    String,
    Hash,
    List,
    Set,
    ZSet,
    Stream,
    /// RedisJSON module (`ReJSON-RL`).
    Json,
    /// The key does not exist (anymore).
    None,
    Other,
}

impl KeyType {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "string" => Self::String,
            "hash" => Self::Hash,
            "list" => Self::List,
            "set" => Self::Set,
            "zset" => Self::ZSet,
            "stream" => Self::Stream,
            "ReJSON-RL" => Self::Json,
            "none" => Self::None,
            _ => Self::Other,
        }
    }

    /// Fixed-width (4 chars) badge for the key list.
    pub fn badge(self) -> &'static str {
        match self {
            Self::String => "STR ",
            Self::Hash => "HASH",
            Self::List => "LIST",
            Self::Set => "SET ",
            Self::ZSet => "ZSET",
            Self::Stream => "STRM",
            Self::Json => "JSON",
            Self::None => "NONE",
            Self::Other => "????",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Hash => "hash",
            Self::List => "list",
            Self::Set => "set",
            Self::ZSet => "zset",
            Self::Stream => "stream",
            Self::Json => "json",
            Self::None => "none",
            Self::Other => "unknown",
        }
    }

    /// Command returning the number of elements, if the type has one.
    pub fn length_command(self) -> Option<&'static str> {
        match self {
            Self::String => Some("STRLEN"),
            Self::Hash => Some("HLEN"),
            Self::List => Some("LLEN"),
            Self::Set => Some("SCARD"),
            Self::ZSet => Some("ZCARD"),
            Self::Stream => Some("XLEN"),
            Self::Json | Self::None | Self::Other => None,
        }
    }
}

/// Lightweight info gathered for every scanned key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyMeta {
    pub name: String,
    pub ktype: KeyType,
    /// Milliseconds to live; `-1` = no expiry, `-2` = missing.
    pub ttl_ms: i64,
}

/// Where to continue reading a collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cursor {
    /// `HSCAN`/`SSCAN` cursor.
    Scan(u64),
    /// `LRANGE`/`ZRANGE` offset.
    Offset(i64),
    /// Last stream id read (`XRANGE` continues after it).
    After(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct StreamEntry {
    pub id: String,
    pub fields: Vec<(String, String)>,
}

/// The (possibly partial) contents of a key.
#[derive(Debug, Clone, PartialEq)]
pub enum ValueData {
    String(Vec<u8>),
    Hash(Vec<(String, String)>),
    List(Vec<String>),
    Set(Vec<String>),
    ZSet(Vec<(String, f64)>),
    Stream(Vec<StreamEntry>),
    Json(String),
    Missing,
    Unsupported(String),
}

impl ValueData {
    /// Number of elements currently loaded.
    pub fn loaded(&self) -> usize {
        match self {
            Self::Hash(v) => v.len(),
            Self::List(v) | Self::Set(v) => v.len(),
            Self::ZSet(v) => v.len(),
            Self::Stream(v) => v.len(),
            Self::String(_) | Self::Json(_) => 1,
            Self::Missing | Self::Unsupported(_) => 0,
        }
    }

    /// Appends a further page of the same type.
    pub fn append(&mut self, more: ValueData) {
        match (self, more) {
            (Self::Hash(a), Self::Hash(b)) => a.extend(b),
            (Self::List(a), Self::List(b)) | (Self::Set(a), Self::Set(b)) => a.extend(b),
            (Self::ZSet(a), Self::ZSet(b)) => a.extend(b),
            (Self::Stream(a), Self::Stream(b)) => a.extend(b),
            _ => {}
        }
    }
}

/// A key with its metadata and its first page(s) of data.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedValue {
    pub key: String,
    pub ktype: KeyType,
    pub ttl_ms: i64,
    /// `MEMORY USAGE`, when the server allows it.
    pub memory: Option<u64>,
    /// Total number of elements (or bytes for strings).
    pub length: Option<u64>,
    pub data: ValueData,
    /// Set when there is more data to load.
    pub next: Option<Cursor>,
}

/// Human readable TTL: `no expiry`, `42s`, `3m 20s`, `2d 4h`.
pub fn format_ttl(ms: i64) -> String {
    match ms {
        -1 => "no expiry".into(),
        i64::MIN..=-2 => "expired".into(),
        0..=999 => format!("{ms}ms"),
        _ => {
            let secs = ms / 1000;
            let (d, h, m, s) = (secs / 86_400, secs / 3600 % 24, secs / 60 % 60, secs % 60);
            if d > 0 {
                format!("{d}d {h}h")
            } else if h > 0 {
                format!("{h}h {m}m")
            } else if m > 0 {
                format!("{m}m {s}s")
            } else {
                format!("{s}s")
            }
        }
    }
}

/// Human readable size: `512 B`, `1.5 KB`, `3.2 MB`.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// `1234567` -> `1,234,567`.
pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_types() {
        assert_eq!(KeyType::parse("zset"), KeyType::ZSet);
        assert_eq!(KeyType::parse("ReJSON-RL"), KeyType::Json);
        assert_eq!(KeyType::parse("weird"), KeyType::Other);
        assert!(KeyType::parse("hash").badge().len() == 4);
    }

    #[test]
    fn ttl_formatting() {
        assert_eq!(format_ttl(-1), "no expiry");
        assert_eq!(format_ttl(-2), "expired");
        assert_eq!(format_ttl(250), "250ms");
        assert_eq!(format_ttl(42_000), "42s");
        assert_eq!(format_ttl(200_000), "3m 20s");
        assert_eq!(format_ttl(7_260_000), "2h 1m");
        assert_eq!(format_ttl(3 * 86_400_000), "3d 0h");
    }

    #[test]
    fn bytes_formatting() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
    }

    #[test]
    fn thousands_separator() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }

    #[test]
    fn append_pages() {
        let mut data = ValueData::List(vec!["a".into()]);
        data.append(ValueData::List(vec!["b".into()]));
        assert_eq!(data.loaded(), 2);
        // Mismatched types are ignored.
        data.append(ValueData::Set(vec!["c".into()]));
        assert_eq!(data.loaded(), 2);
    }
}
