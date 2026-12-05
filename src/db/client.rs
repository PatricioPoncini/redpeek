//! Async operations against a Redis server.
//!
//! Every function takes a `&mut Conn`. The multiplexed connection is cheap to
//! clone, so the app clones it into each spawned task.

use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use redis::aio::MultiplexedConnection;
use redis::{IntoConnectionInfo, RedisResult, Value};

use super::format::lossy;
use super::types::{Cursor, KeyMeta, KeyType, LoadedValue, StreamEntry, ValueData};

pub type Conn = MultiplexedConnection;

/// Elements fetched per page for collections.
pub const PAGE_SIZE: i64 = 100;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const RAW_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnInfo {
    pub addr: String,
    pub db: i64,
}

/// Connects to `url`, optionally overriding the database index.
pub async fn connect(url: &str, db: Option<i64>) -> Result<(Conn, ConnInfo)> {
    let mut info = url
        .into_connection_info()
        .with_context(|| format!("invalid Redis URL '{url}'"))?;
    if let Some(db) = db {
        info.redis.db = db;
    }
    let meta = ConnInfo {
        addr: info.addr.to_string(),
        db: info.redis.db,
    };
    let client = redis::Client::open(info)?;
    let conn = tokio::time::timeout(CONNECT_TIMEOUT, client.get_multiplexed_async_connection())
        .await
        .map_err(|_| anyhow!("timed out connecting to {}", meta.addr))?
        .with_context(|| format!("could not connect to {}", meta.addr))?;
    Ok((conn, meta))
}

pub async fn dbsize(con: &mut Conn) -> Result<u64> {
    let size: u64 = redis::cmd("DBSIZE").query_async(con).await?;
    Ok(size)
}

/// One `SCAN` round-trip. Returns the next cursor (`0` = done) and the keys.
pub async fn scan_page(
    con: &mut Conn,
    cursor: u64,
    pattern: &str,
    count: usize,
) -> Result<(u64, Vec<String>)> {
    let (next, keys): (u64, Vec<String>) = redis::cmd("SCAN")
        .arg(cursor)
        .arg("MATCH")
        .arg(pattern)
        .arg("COUNT")
        .arg(count)
        .query_async(con)
        .await?;
    Ok((next, keys))
}

/// Type and TTL of many keys in a single pipelined round-trip.
pub async fn key_meta(con: &mut Conn, keys: &[String]) -> Result<Vec<KeyMeta>> {
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let mut pipe = redis::pipe();
    for key in keys {
        pipe.cmd("TYPE").arg(key).cmd("PTTL").arg(key);
    }
    let replies: Vec<Value> = pipe.query_async(con).await?;
    let metas = keys
        .iter()
        .zip(replies.chunks(2))
        .map(|(name, pair)| {
            let ktype = pair
                .first()
                .and_then(|v| redis::from_redis_value::<String>(v).ok())
                .map(|t| KeyType::parse(&t))
                .unwrap_or(KeyType::Other);
            let ttl_ms = pair
                .get(1)
                .and_then(|v| redis::from_redis_value::<i64>(v).ok())
                .unwrap_or(-1);
            KeyMeta {
                name: name.clone(),
                ktype,
                ttl_ms,
            }
        })
        .collect();
    Ok(metas)
}

/// Loads a key: type, TTL, memory, length and the first page of data.
pub async fn fetch_value(con: &mut Conn, key: &str) -> Result<LoadedValue> {
    let (raw_type, ttl_ms): (String, i64) = redis::pipe()
        .cmd("TYPE")
        .arg(key)
        .cmd("PTTL")
        .arg(key)
        .query_async(con)
        .await?;
    let ktype = KeyType::parse(&raw_type);
    if ktype == KeyType::None {
        return Ok(LoadedValue {
            key: key.into(),
            ktype,
            ttl_ms: -2,
            memory: None,
            length: None,
            data: ValueData::Missing,
            next: None,
        });
    }

    // MEMORY USAGE can be disabled (e.g. managed Redis); it's optional.
    let memory: RedisResult<Option<u64>> = redis::cmd("MEMORY")
        .arg("USAGE")
        .arg(key)
        .query_async(con)
        .await;
    let memory = memory.ok().flatten();

    let length = match ktype.length_command() {
        Some(cmd) => {
            let len: RedisResult<u64> = redis::cmd(cmd).arg(key).query_async(con).await;
            len.ok()
        }
        None => None,
    };

    let (data, next) = fetch_page(con, key, ktype, None).await?;
    Ok(LoadedValue {
        key: key.into(),
        ktype,
        ttl_ms,
        memory,
        length,
        data,
        next,
    })
}

/// Loads one page of a key's data, starting at `cursor` (`None` = beginning).
pub async fn fetch_page(
    con: &mut Conn,
    key: &str,
    ktype: KeyType,
    cursor: Option<Cursor>,
) -> Result<(ValueData, Option<Cursor>)> {
    let scan_pos = match &cursor {
        Some(Cursor::Scan(pos)) => *pos,
        _ => 0,
    };
    let offset = match &cursor {
        Some(Cursor::Offset(off)) => *off,
        _ => 0,
    };
    let next_scan = |pos: u64| (pos != 0).then_some(Cursor::Scan(pos));
    let next_offset =
        |got: usize| (got as i64 == PAGE_SIZE).then_some(Cursor::Offset(offset + PAGE_SIZE));

    match ktype {
        KeyType::String => {
            let value: Option<Vec<u8>> = redis::cmd("GET").arg(key).query_async(con).await?;
            Ok((ValueData::String(value.unwrap_or_default()), None))
        }
        KeyType::Hash => {
            let (pos, flat): (u64, Vec<Vec<u8>>) = redis::cmd("HSCAN")
                .arg(key)
                .arg(scan_pos)
                .arg("COUNT")
                .arg(PAGE_SIZE)
                .query_async(con)
                .await?;
            let pairs = flat
                .chunks_exact(2)
                .map(|pair| (lossy(&pair[0]), lossy(&pair[1])))
                .collect();
            Ok((ValueData::Hash(pairs), next_scan(pos)))
        }
        KeyType::Set => {
            let (pos, members): (u64, Vec<Vec<u8>>) = redis::cmd("SSCAN")
                .arg(key)
                .arg(scan_pos)
                .arg("COUNT")
                .arg(PAGE_SIZE)
                .query_async(con)
                .await?;
            let members = members.iter().map(|m| lossy(m)).collect();
            Ok((ValueData::Set(members), next_scan(pos)))
        }
        KeyType::List => {
            let items: Vec<Vec<u8>> = redis::cmd("LRANGE")
                .arg(key)
                .arg(offset)
                .arg(offset + PAGE_SIZE - 1)
                .query_async(con)
                .await?;
            let next = next_offset(items.len());
            Ok((
                ValueData::List(items.iter().map(|i| lossy(i)).collect()),
                next,
            ))
        }
        KeyType::ZSet => {
            let flat: Vec<Vec<u8>> = redis::cmd("ZRANGE")
                .arg(key)
                .arg(offset)
                .arg(offset + PAGE_SIZE - 1)
                .arg("WITHSCORES")
                .query_async(con)
                .await?;
            let members: Vec<(String, f64)> = flat
                .chunks_exact(2)
                .map(|pair| {
                    let score = lossy(&pair[1]).parse().unwrap_or(f64::NAN);
                    (lossy(&pair[0]), score)
                })
                .collect();
            let next = next_offset(members.len());
            Ok((ValueData::ZSet(members), next))
        }
        KeyType::Stream => {
            let start = match &cursor {
                Some(Cursor::After(id)) => format!("({id}"),
                _ => "-".into(),
            };
            let raw: Value = redis::cmd("XRANGE")
                .arg(key)
                .arg(start)
                .arg("+")
                .arg("COUNT")
                .arg(PAGE_SIZE)
                .query_async(con)
                .await?;
            let entries = parse_stream(raw);
            let next = (entries.len() as i64 == PAGE_SIZE)
                .then(|| entries.last().map(|e| Cursor::After(e.id.clone())))
                .flatten();
            Ok((ValueData::Stream(entries), next))
        }
        KeyType::Json => {
            let json: Option<String> = redis::cmd("JSON.GET").arg(key).query_async(con).await?;
            Ok((ValueData::Json(json.unwrap_or_default()), None))
        }
        KeyType::None => Ok((ValueData::Missing, None)),
        KeyType::Other => Ok((
            ValueData::Unsupported(
                "this data type is not supported yet; use the console (:)".into(),
            ),
            None,
        )),
    }
}

fn parse_stream(raw: Value) -> Vec<StreamEntry> {
    let Value::Array(entries) = raw else {
        return Vec::new();
    };
    entries
        .into_iter()
        .filter_map(|entry| {
            let Value::Array(mut parts) = entry else {
                return None;
            };
            if parts.len() != 2 {
                return None;
            }
            let fields = parts.pop()?;
            let id = parts.pop()?;
            let id: String = redis::from_redis_value(&id).ok()?;
            let flat: Vec<Vec<u8>> = redis::from_redis_value(&fields).ok()?;
            let fields = flat
                .chunks_exact(2)
                .map(|pair| (lossy(&pair[0]), lossy(&pair[1])))
                .collect();
            Some(StreamEntry { id, fields })
        })
        .collect()
}

// ---------------------------------------------------------------- writes

/// Deletes a key. Returns whether it existed.
pub async fn delete(con: &mut Conn, key: &str) -> Result<bool> {
    let removed: i64 = redis::cmd("DEL").arg(key).query_async(con).await?;
    Ok(removed > 0)
}

/// Overwrites a string value keeping its TTL (Redis >= 6.0).
pub async fn set_string(con: &mut Conn, key: &str, value: &str) -> Result<()> {
    let _: () = redis::cmd("SET")
        .arg(key)
        .arg(value)
        .arg("KEEPTTL")
        .query_async(con)
        .await?;
    Ok(())
}

/// Sets a TTL in seconds, or removes it with `None`.
pub async fn set_ttl(con: &mut Conn, key: &str, seconds: Option<i64>) -> Result<()> {
    let changed: i64 = match seconds {
        Some(secs) => {
            redis::cmd("EXPIRE")
                .arg(key)
                .arg(secs)
                .query_async(con)
                .await?
        }
        None => redis::cmd("PERSIST").arg(key).query_async(con).await?,
    };
    if changed == 0 && seconds.is_some() {
        bail!("key '{key}' does not exist");
    }
    Ok(())
}

/// Renames a key, refusing to overwrite an existing one.
pub async fn rename(con: &mut Conn, from: &str, to: &str) -> Result<()> {
    let renamed: i64 = redis::cmd("RENAMENX")
        .arg(from)
        .arg(to)
        .query_async(con)
        .await?;
    if renamed == 0 {
        bail!("key '{to}' already exists");
    }
    Ok(())
}

/// Runs an arbitrary command typed in the console.
pub async fn raw(con: &mut Conn, args: &[String]) -> Result<Value, String> {
    let Some((name, rest)) = args.split_first() else {
        return Err("empty command".into());
    };
    let mut cmd = redis::cmd(name);
    for arg in rest {
        cmd.arg(arg);
    }
    let call = async {
        let reply: RedisResult<Value> = cmd.query_async(con).await;
        reply
    };
    match tokio::time::timeout(RAW_TIMEOUT, call).await {
        Err(_) => Err(format!("timed out after {}s", RAW_TIMEOUT.as_secs())),
        Ok(Ok(value)) => Ok(value),
        Ok(Err(err)) => Err(err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bulk(s: &str) -> Value {
        Value::BulkString(s.as_bytes().to_vec())
    }

    #[test]
    fn parses_xrange_reply() {
        let raw = Value::Array(vec![
            Value::Array(vec![
                bulk("1-0"),
                Value::Array(vec![bulk("event"), bulk("login"), bulk("user"), bulk("42")]),
            ]),
            Value::Array(vec![
                bulk("2-0"),
                Value::Array(vec![bulk("event"), bulk("logout")]),
            ]),
        ]);
        let entries = parse_stream(raw);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, "1-0");
        assert_eq!(entries[0].fields[1], ("user".into(), "42".into()));
    }

    #[test]
    fn parse_stream_ignores_garbage() {
        assert!(parse_stream(Value::Nil).is_empty());
        assert!(parse_stream(Value::Array(vec![Value::Int(1)])).is_empty());
    }
}
