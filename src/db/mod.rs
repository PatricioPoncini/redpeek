//! Redis access layer. Knows nothing about the UI.

pub mod client;
pub mod format;
pub mod types;

pub use client::{Conn, ConnInfo, PAGE_SIZE};
pub use types::{Cursor, KeyMeta, KeyType, LoadedValue, StreamEntry, ValueData};
