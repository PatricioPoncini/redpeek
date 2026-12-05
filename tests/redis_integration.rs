//! Integration tests against a real Redis.
//!
//! They only run when `REDPEEK_TEST_URL` is set, e.g.:
//!
//! ```sh
//! make redis-up
//! REDPEEK_TEST_URL=redis://127.0.0.1:6379/15 cargo test --test redis_integration
//! ```
//!
//! Every test works on its own key prefix and cleans up after itself.

use redpeek::db::client::{self, Conn};
use redpeek::db::{KeyType, ValueData};

async fn connect() -> Option<Conn> {
    let url = std::env::var("REDPEEK_TEST_URL").ok()?;
    let (conn, _) = client::connect(&url, None).await.expect("connect");
    Some(conn)
}

async fn cmd(conn: &mut Conn, args: &[&str]) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    client::raw(conn, &args).await.expect("command failed");
}

async fn cleanup(conn: &mut Conn, prefix: &str) {
    let (_, keys) = client::scan_page(conn, 0, &format!("{prefix}*"), 10_000)
        .await
        .unwrap();
    for key in keys {
        client::delete(conn, &key).await.unwrap();
    }
}

macro_rules! require_redis {
    () => {
        match connect().await {
            Some(conn) => conn,
            None => {
                eprintln!("skipped: REDPEEK_TEST_URL not set");
                return;
            }
        }
    };
}

#[tokio::test]
async fn scans_and_types_every_kind() {
    let mut conn = require_redis!();
    let p = "redpeek-test:types:";
    cleanup(&mut conn, p).await;

    cmd(&mut conn, &["SET", &format!("{p}str"), "{\"a\":1}"]).await;
    cmd(
        &mut conn,
        &["HSET", &format!("{p}hash"), "f1", "v1", "f2", "v2"],
    )
    .await;
    cmd(&mut conn, &["RPUSH", &format!("{p}list"), "a", "b", "c"]).await;
    cmd(&mut conn, &["SADD", &format!("{p}set"), "x", "y"]).await;
    cmd(
        &mut conn,
        &["ZADD", &format!("{p}zset"), "1", "one", "2.5", "two"],
    )
    .await;
    cmd(
        &mut conn,
        &["XADD", &format!("{p}stream"), "*", "event", "login"],
    )
    .await;
    cmd(&mut conn, &["EXPIRE", &format!("{p}str"), "300"]).await;

    let mut found = Vec::new();
    let mut cursor = 0;
    loop {
        let (next, keys) = client::scan_page(&mut conn, cursor, &format!("{p}*"), 100)
            .await
            .unwrap();
        found.extend(keys);
        cursor = next;
        if cursor == 0 {
            break;
        }
    }
    found.sort();
    assert_eq!(found.len(), 6);

    let metas = client::key_meta(&mut conn, &found).await.unwrap();
    let type_of = |suffix: &str| {
        metas
            .iter()
            .find(|m| m.name == format!("{p}{suffix}"))
            .map(|m| m.ktype)
    };
    assert_eq!(type_of("str"), Some(KeyType::String));
    assert_eq!(type_of("hash"), Some(KeyType::Hash));
    assert_eq!(type_of("list"), Some(KeyType::List));
    assert_eq!(type_of("set"), Some(KeyType::Set));
    assert_eq!(type_of("zset"), Some(KeyType::ZSet));
    assert_eq!(type_of("stream"), Some(KeyType::Stream));
    let str_meta = metas.iter().find(|m| m.name.ends_with("str")).unwrap();
    assert!(str_meta.ttl_ms > 0);

    let hash = client::fetch_value(&mut conn, &format!("{p}hash"))
        .await
        .unwrap();
    assert_eq!(hash.length, Some(2));
    let ValueData::Hash(mut pairs) = hash.data else {
        panic!("not a hash")
    };
    pairs.sort();
    assert_eq!(pairs[0], ("f1".into(), "v1".into()));

    let zset = client::fetch_value(&mut conn, &format!("{p}zset"))
        .await
        .unwrap();
    assert_eq!(
        zset.data,
        ValueData::ZSet(vec![("one".into(), 1.0), ("two".into(), 2.5)])
    );

    let stream = client::fetch_value(&mut conn, &format!("{p}stream"))
        .await
        .unwrap();
    let ValueData::Stream(entries) = stream.data else {
        panic!("not a stream")
    };
    assert_eq!(entries[0].fields, vec![("event".into(), "login".into())]);

    let missing = client::fetch_value(&mut conn, &format!("{p}nope"))
        .await
        .unwrap();
    assert_eq!(missing.data, ValueData::Missing);

    cleanup(&mut conn, p).await;
}

#[tokio::test]
async fn paginates_big_lists() {
    let mut conn = require_redis!();
    let p = "redpeek-test:pages:";
    cleanup(&mut conn, p).await;
    let key = format!("{p}list");

    let mut args = vec!["RPUSH".to_string(), key.clone()];
    args.extend((0..250).map(|i| i.to_string()));
    client::raw(&mut conn, &args).await.unwrap();

    let first = client::fetch_value(&mut conn, &key).await.unwrap();
    assert_eq!(first.data.loaded(), client::PAGE_SIZE as usize);
    let mut data = first.data;
    let mut next = first.next;
    while let Some(cursor) = next {
        let (page, after) = client::fetch_page(&mut conn, &key, KeyType::List, Some(cursor))
            .await
            .unwrap();
        data.append(page);
        next = after;
    }
    assert_eq!(data.loaded(), 250);

    cleanup(&mut conn, p).await;
}

#[tokio::test]
async fn writes_keep_ttl_and_rename_safely() {
    let mut conn = require_redis!();
    let p = "redpeek-test:writes:";
    cleanup(&mut conn, p).await;
    let a = format!("{p}a");
    let b = format!("{p}b");

    cmd(&mut conn, &["SET", &a, "old", "EX", "600"]).await;
    client::set_string(&mut conn, &a, "new").await.unwrap();
    let value = client::fetch_value(&mut conn, &a).await.unwrap();
    assert_eq!(value.data, ValueData::String(b"new".to_vec()));
    assert!(value.ttl_ms > 0, "KEEPTTL must preserve the TTL");

    client::set_ttl(&mut conn, &a, None).await.unwrap();
    assert_eq!(client::fetch_value(&mut conn, &a).await.unwrap().ttl_ms, -1);

    cmd(&mut conn, &["SET", &b, "taken"]).await;
    assert!(
        client::rename(&mut conn, &a, &b).await.is_err(),
        "must not overwrite"
    );
    client::delete(&mut conn, &b).await.unwrap();
    client::rename(&mut conn, &a, &b).await.unwrap();
    assert!(client::delete(&mut conn, &b).await.unwrap());
    assert!(!client::delete(&mut conn, &b).await.unwrap());

    cleanup(&mut conn, p).await;
}
