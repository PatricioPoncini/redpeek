//! Application state and every operation that mutates it.
//!
//! Redis work never blocks the UI: each operation is spawned as a tokio task
//! with a clone of the multiplexed connection and reports back through a
//! [`Msg`]. Generation/request counters drop replies that arrive too late.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::time::{Duration, Instant};

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::Matcher;
use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinHandle;

use crate::clipboard;
use crate::config::{Config, Target};
use crate::console::{self, History};
use crate::db::client::{self, Conn, ConnInfo};
use crate::db::format::{compact_json, format_reply, lossy};
use crate::db::{Cursor, KeyMeta, LoadedValue, ValueData};
use crate::input::Input;
use crate::peek::{self, Peek};
use crate::tree::{KeyTree, Row, RowKind};

const FETCH_DEBOUNCE: Duration = Duration::from_millis(120);
const ROWS_THROTTLE: Duration = Duration::from_millis(150);
const STATUS_TTL: Duration = Duration::from_secs(5);
const CONSOLE_MAX_LINES: usize = 2000;
pub const PAGE_JUMP: isize = 10;

/// Results coming back from background tasks.
pub enum Msg {
    Connected {
        gen: u64,
        conn: Conn,
        info: ConnInfo,
    },
    ConnectFailed {
        gen: u64,
        error: String,
    },
    DbSize {
        gen: u64,
        size: u64,
    },
    ScanBatch {
        gen: u64,
        keys: Vec<KeyMeta>,
        done: bool,
    },
    ScanFailed {
        gen: u64,
        error: String,
    },
    Value {
        req: u64,
        value: LoadedValue,
    },
    Page {
        req: u64,
        data: ValueData,
        next: Option<Cursor>,
    },
    ValueFailed {
        req: u64,
        error: String,
    },
    Written {
        message: String,
        effect: Effect,
    },
    WriteFailed {
        error: String,
    },
    Console {
        lines: Vec<String>,
    },
}

/// What to update locally after a successful write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Deleted(String),
    Renamed { from: String, to: String },
    Reload(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnState {
    Connecting,
    Connected,
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Filter,
    Console,
    Help,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Keys,
    Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Info,
    Error,
}

#[derive(Debug, Clone)]
pub struct Status {
    pub text: String,
    pub kind: StatusKind,
    pub at: Instant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputKind {
    EditString { key: String },
    SetTtl { key: String },
    Rename { key: String },
}

impl InputKind {
    pub fn title(&self) -> String {
        match self {
            Self::EditString { key } => format!(" Edit value · {key} "),
            Self::SetTtl { key } => format!(" Set TTL · {key} "),
            Self::Rename { key } => format!(" Rename · {key} "),
        }
    }

    pub fn hint(&self) -> &'static str {
        match self {
            Self::EditString { .. } => "Enter save (TTL is kept) · Esc cancel",
            Self::SetTtl { .. } => {
                "seconds · empty or -1 removes the TTL · Enter save · Esc cancel"
            }
            Self::Rename { .. } => "fails if the new name exists · Enter save · Esc cancel",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Modal {
    ConfirmDelete { key: String },
    Input { kind: InputKind, input: Input },
    Profiles { names: Vec<String>, selected: usize },
}

pub struct ConsoleState {
    pub open: bool,
    pub input: Input,
    pub output: Vec<String>,
    /// Lines scrolled up from the bottom.
    pub scroll: usize,
    pub history: History,
}

pub struct App {
    pub config: Config,
    pub target: Target,
    pub readonly: bool,
    cli_readonly: bool,
    pub separator: String,

    pub conn_state: ConnState,
    pub addr: String,
    pub db: i64,
    pub dbsize: Option<u64>,
    conn: Option<Conn>,
    conn_gen: u64,
    tx: UnboundedSender<Msg>,

    pub keys: HashMap<String, KeyMeta>,
    tree: KeyTree,
    pub rows: Vec<Row>,
    /// Number of keys matching the fuzzy filter, when one is active.
    pub matched: Option<usize>,
    expanded: HashSet<String>,
    pub selected: usize,
    pub list_offset: usize,
    rows_dirty: bool,
    last_rows_build: Instant,
    matcher: Matcher,

    pub filter: Input,
    pub server_pattern: String,
    pub scanning: bool,
    scan_gen: u64,
    scan_task: Option<JoinHandle<()>>,

    pub value: Option<LoadedValue>,
    pub value_loading: bool,
    pub value_scroll: usize,
    value_req: u64,
    pub page_loading: bool,
    pending_fetch: Option<(String, Instant)>,

    pub focus: Focus,
    pub mode: Mode,
    pub modal: Option<Modal>,
    pub console: ConsoleState,
    pub status: Option<Status>,
    /// The redis-cli command equivalent to the last action.
    pub peek: Option<Peek>,
    pub show_peek: bool,
    /// After a write, the reload of this key must not replace the write command.
    peek_sticky: Option<String>,
    pub tick: u64,
    pub should_quit: bool,
}

impl App {
    pub fn new(
        config: Config,
        target: Target,
        cli_readonly: bool,
        separator: String,
        tx: UnboundedSender<Msg>,
        history: History,
    ) -> Self {
        Self {
            show_peek: config.show_commands,
            peek: None,
            peek_sticky: None,
            readonly: target.readonly || cli_readonly,
            db: target.db.unwrap_or(0),
            addr: String::new(),
            tree: KeyTree::new(separator.clone()),
            config,
            target,
            cli_readonly,
            separator,
            conn_state: ConnState::Connecting,
            dbsize: None,
            conn: None,
            conn_gen: 0,
            tx,
            keys: HashMap::new(),
            rows: Vec::new(),
            matched: None,
            expanded: HashSet::new(),
            selected: 0,
            list_offset: 0,
            rows_dirty: false,
            last_rows_build: Instant::now(),
            matcher: Matcher::new(nucleo_matcher::Config::DEFAULT),
            filter: Input::default(),
            server_pattern: "*".into(),
            scanning: false,
            scan_gen: 0,
            scan_task: None,
            value: None,
            value_loading: false,
            value_scroll: 0,
            value_req: 0,
            page_loading: false,
            pending_fetch: None,
            focus: Focus::Keys,
            mode: Mode::Normal,
            modal: None,
            console: ConsoleState {
                open: false,
                input: Input::default(),
                output: Vec::new(),
                scroll: 0,
                history,
            },
            status: None,
            tick: 0,
            should_quit: false,
        }
    }

    // ------------------------------------------------------------ plumbing

    /// Runs `task` in the background with a clone of the connection.
    /// Returns `false` (and reports it) when not connected.
    fn spawn<F, Fut>(&mut self, task: F) -> bool
    where
        F: FnOnce(Conn) -> Fut,
        Fut: Future<Output = Msg> + Send + 'static,
    {
        let Some(conn) = self.conn.clone() else {
            self.set_error("not connected (press r to retry)");
            return false;
        };
        let tx = self.tx.clone();
        let fut = task(conn);
        tokio::spawn(async move {
            let _ = tx.send(fut.await);
        });
        true
    }

    pub fn set_info(&mut self, text: impl Into<String>) {
        self.status = Some(Status {
            text: text.into(),
            kind: StatusKind::Info,
            at: Instant::now(),
        });
    }

    pub fn set_error(&mut self, text: impl Into<String>) {
        self.status = Some(Status {
            text: text.into(),
            kind: StatusKind::Error,
            at: Instant::now(),
        });
    }

    pub fn on_tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        if let Some((key, at)) = &self.pending_fetch {
            if at.elapsed() >= FETCH_DEBOUNCE {
                let key = key.clone();
                self.fetch_value(key);
            }
        }
        if self.rows_dirty {
            self.refresh_rows();
        }
        if self
            .status
            .as_ref()
            .is_some_and(|s| s.at.elapsed() > STATUS_TTL)
        {
            self.status = None;
        }
    }

    pub fn handle_msg(&mut self, msg: Msg) {
        match msg {
            Msg::Connected { gen, conn, info } if gen == self.conn_gen => {
                self.conn = Some(conn);
                self.conn_state = ConnState::Connected;
                self.addr = info.addr;
                self.db = info.db;
                self.start_scan();
                let scan = peek::scan(&self.server_pattern, self.config.scan_count.max(1));
                let mut connect = peek::connect(&self.target.url, self.db);
                connect.related = vec![scan.command, "DBSIZE".into()];
                self.peek = Some(connect);
            }
            Msg::ConnectFailed { gen, error } if gen == self.conn_gen => {
                self.conn_state = ConnState::Failed(error.clone());
                self.set_error(error);
            }
            Msg::DbSize { gen, size } if gen == self.scan_gen => self.dbsize = Some(size),
            Msg::ScanBatch { gen, keys, done } if gen == self.scan_gen => {
                for meta in keys {
                    if !self.keys.contains_key(&meta.name) {
                        self.tree.insert(&meta.name);
                    }
                    self.keys.insert(meta.name.clone(), meta);
                }
                self.rows_dirty = true;
                if done {
                    self.scanning = false;
                    self.scan_task = None;
                    self.refresh_rows();
                } else if self.last_rows_build.elapsed() >= ROWS_THROTTLE {
                    self.refresh_rows();
                }
            }
            Msg::ScanFailed { gen, error } if gen == self.scan_gen => {
                self.scanning = false;
                self.set_error(format!("scan failed: {error}"));
            }
            Msg::Value { req, value } if req == self.value_req => {
                let same_key = self.value.as_ref().is_some_and(|v| v.key == value.key);
                if !same_key {
                    self.value_scroll = 0;
                }
                self.value_loading = false;
                self.page_loading = false;
                if let Some(meta) = self.keys.get_mut(&value.key) {
                    meta.ttl_ms = value.ttl_ms;
                    meta.ktype = value.ktype;
                }
                if self.peek_sticky.as_deref() == Some(value.key.as_str()) {
                    self.peek_sticky = None;
                } else {
                    self.peek = Some(peek::value(&value));
                }
                self.value = Some(value);
            }
            Msg::Page { req, data, next } if req == self.value_req => {
                self.page_loading = false;
                if let Some(value) = &mut self.value {
                    value.data.append(data);
                    value.next = next;
                }
            }
            Msg::ValueFailed { req, error } if req == self.value_req => {
                self.value_loading = false;
                self.page_loading = false;
                self.set_error(error);
            }
            Msg::Written { message, effect } => {
                self.set_info(message);
                self.apply_effect(effect);
            }
            Msg::WriteFailed { error } => self.set_error(error),
            Msg::Console { lines } => {
                self.console.output.extend(lines);
                let overflow = self.console.output.len().saturating_sub(CONSOLE_MAX_LINES);
                self.console.output.drain(..overflow);
                self.console.scroll = 0;
            }
            // Stale reply from an older connection/scan/request.
            _ => {}
        }
    }

    fn apply_effect(&mut self, effect: Effect) {
        match effect {
            Effect::Deleted(key) => {
                if self.keys.remove(&key).is_some() {
                    self.dbsize = self.dbsize.map(|n| n.saturating_sub(1));
                }
                self.rebuild_tree();
                if self.value.as_ref().is_some_and(|v| v.key == key) {
                    self.value = None;
                }
            }
            Effect::Renamed { from, to } => {
                if let Some(mut meta) = self.keys.remove(&from) {
                    meta.name = to.clone();
                    self.keys.insert(to.clone(), meta);
                }
                self.rebuild_tree();
                self.select_key(&to);
                self.fetch_value(to);
            }
            Effect::Reload(key) => self.fetch_value(key),
        }
    }

    // ---------------------------------------------------------- connection

    pub fn connect(&mut self) {
        if let Some(task) = self.scan_task.take() {
            task.abort();
        }
        self.conn_gen += 1;
        self.scan_gen += 1;
        self.value_req += 1;
        self.conn = None;
        self.conn_state = ConnState::Connecting;
        self.scanning = false;
        self.dbsize = None;
        self.keys.clear();
        self.rebuild_tree();
        self.value = None;
        self.value_loading = false;
        self.pending_fetch = None;

        let gen = self.conn_gen;
        let url = self.target.url.clone();
        let db = self.target.db;
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let msg = match client::connect(&url, db).await {
                Ok((conn, info)) => Msg::Connected { gen, conn, info },
                Err(err) => Msg::ConnectFailed {
                    gen,
                    error: format!("{err:#}"),
                },
            };
            let _ = tx.send(msg);
        });
    }

    pub fn switch_db(&mut self, db: i64) {
        if db == self.db && self.conn.is_some() {
            return;
        }
        self.target.db = Some(db);
        self.expanded.clear();
        self.connect();
        self.set_info(format!("switched to db{db}"));
    }

    pub fn open_profiles(&mut self) {
        let names = self.config.profile_names();
        if names.is_empty() {
            self.set_error("no profiles configured (see config.example.toml)");
            return;
        }
        let selected = names
            .iter()
            .position(|n| *n == self.target.name)
            .unwrap_or(0);
        self.modal = Some(Modal::Profiles { names, selected });
    }

    pub fn choose_profile(&mut self, name: &str) {
        let Some(target) = self.config.profile_target(name) else {
            self.set_error(format!("unknown profile '{name}'"));
            return;
        };
        self.readonly = target.readonly || self.cli_readonly;
        self.target = target;
        self.expanded.clear();
        self.filter.clear();
        self.server_pattern = "*".into();
        self.connect();
        self.set_info(format!("connecting to profile '{name}'"));
    }

    // ---------------------------------------------------------------- scan

    pub fn start_scan(&mut self) {
        if let Some(task) = self.scan_task.take() {
            task.abort();
        }
        self.scan_gen += 1;
        self.keys.clear();
        self.rebuild_tree();

        let Some(conn) = self.conn.clone() else {
            self.scanning = false;
            return;
        };
        self.scanning = true;
        let gen = self.scan_gen;
        let pattern = self.server_pattern.clone();
        let count = self.config.scan_count.max(1);
        self.peek = Some(peek::scan(&pattern, count));
        let tx = self.tx.clone();

        self.scan_task = Some(tokio::spawn(async move {
            let mut conn = conn;
            if let Ok(size) = client::dbsize(&mut conn).await {
                let _ = tx.send(Msg::DbSize { gen, size });
            }
            let mut cursor = 0u64;
            loop {
                let page = async {
                    let (next, keys) =
                        client::scan_page(&mut conn, cursor, &pattern, count).await?;
                    let metas = client::key_meta(&mut conn, &keys).await?;
                    anyhow::Ok((next, metas))
                }
                .await;
                match page {
                    Ok((next, keys)) => {
                        cursor = next;
                        let done = cursor == 0;
                        if tx.send(Msg::ScanBatch { gen, keys, done }).is_err() || done {
                            return;
                        }
                    }
                    Err(err) => {
                        let _ = tx.send(Msg::ScanFailed {
                            gen,
                            error: format!("{err:#}"),
                        });
                        return;
                    }
                }
            }
        }));
    }

    /// `r`: reconnect if needed, otherwise rescan and reload the open value.
    pub fn rescan(&mut self) {
        if self.conn.is_none() {
            self.connect();
            return;
        }
        self.start_scan();
        if let Some(key) = self.value.as_ref().map(|v| v.key.clone()) {
            self.fetch_value(key);
        }
    }

    // ---------------------------------------------------------------- rows

    fn rebuild_tree(&mut self) {
        self.tree = KeyTree::from_keys(&self.separator, self.keys.keys().map(String::as_str));
        self.refresh_rows();
    }

    /// Recomputes visible rows (tree or filtered), keeping the selection.
    pub fn refresh_rows(&mut self) {
        let previous = self.rows.get(self.selected).map(Row::id);
        let query = self.filter.value();

        self.rows = if query.is_empty() || is_server_pattern(query) {
            self.matched = None;
            self.tree.rows(&self.expanded, false)
        } else {
            let pattern = Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart);
            let matched = pattern.match_list(self.keys.keys(), &mut self.matcher);
            self.matched = Some(matched.len());
            KeyTree::from_keys(&self.separator, matched.iter().map(|(key, _)| key.as_str()))
                .rows(&HashSet::new(), true)
        };

        if let Some(id) = previous {
            if let Some(index) = self.rows.iter().position(|row| row.id() == id) {
                self.selected = index;
            }
        }
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        self.rows_dirty = false;
        self.last_rows_build = Instant::now();
    }

    pub fn selected_row(&self) -> Option<&Row> {
        self.rows.get(self.selected)
    }

    pub fn selected_key(&self) -> Option<String> {
        match &self.selected_row()?.kind {
            RowKind::Key { name } => Some(name.clone()),
            RowKind::Folder { .. } => None,
        }
    }

    /// Selects `key`, expanding its folders if needed.
    fn select_key(&mut self, key: &str) {
        for path in self.tree.ancestors(key) {
            self.expanded.insert(path);
        }
        self.refresh_rows();
        if let Some(index) = self
            .rows
            .iter()
            .position(|row| matches!(&row.kind, RowKind::Key { name } if name == key))
        {
            self.selected = index;
        }
    }

    fn on_selection_changed(&mut self) {
        if let Some(key) = self.selected_key() {
            if self.value.as_ref().map(|v| &v.key) != Some(&key) {
                self.pending_fetch = Some((key, Instant::now()));
            }
        }
    }

    // ---------------------------------------------------------- navigation

    pub fn move_selection(&mut self, delta: isize) {
        if self.rows.is_empty() {
            return;
        }
        let last = self.rows.len() as isize - 1;
        let next = (self.selected as isize + delta).clamp(0, last) as usize;
        if next != self.selected {
            self.selected = next;
            self.on_selection_changed();
        }
    }

    pub fn select_first(&mut self) {
        self.move_selection(isize::MIN / 2);
    }

    pub fn select_last(&mut self) {
        self.move_selection(isize::MAX / 2);
    }

    /// Enter: toggle a folder, or open a key in the value pane.
    pub fn activate(&mut self) {
        match self.selected_row().map(|row| row.kind.clone()) {
            Some(RowKind::Folder { path, expanded, .. }) => self.set_expanded(&path, !expanded),
            Some(RowKind::Key { name }) => {
                if self.value.as_ref().map(|v| &v.key) != Some(&name) {
                    self.fetch_value(name);
                }
                self.focus = Focus::Value;
            }
            None => {}
        }
    }

    /// `l` / →: expand a folder or open a key.
    pub fn expand(&mut self) {
        match self.selected_row().map(|row| row.kind.clone()) {
            Some(RowKind::Folder {
                path,
                expanded: false,
                ..
            }) => self.set_expanded(&path, true),
            Some(RowKind::Folder { .. }) => self.move_selection(1),
            Some(RowKind::Key { .. }) => self.activate(),
            None => {}
        }
    }

    /// `h` / ←: collapse a folder or jump to the parent folder.
    pub fn collapse(&mut self) {
        let Some(row) = self.selected_row().cloned() else {
            return;
        };
        if let RowKind::Folder {
            path,
            expanded: true,
            ..
        } = &row.kind
        {
            if self.filter.is_empty() {
                self.set_expanded(path, false);
                return;
            }
        }
        if row.depth == 0 {
            return;
        }
        if let Some(parent) = self.rows[..self.selected]
            .iter()
            .rposition(|r| r.depth + 1 == row.depth)
        {
            self.selected = parent;
        }
    }

    pub fn toggle_folder(&mut self) {
        if let Some(RowKind::Folder { path, expanded, .. }) =
            self.selected_row().map(|row| row.kind.clone())
        {
            self.set_expanded(&path, !expanded);
        }
    }

    fn set_expanded(&mut self, path: &str, expand: bool) {
        if !self.filter.is_empty() {
            return; // filtered view is always fully expanded
        }
        if expand {
            self.expanded.insert(path.to_string());
        } else {
            self.expanded.remove(path);
        }
        self.refresh_rows();
    }

    pub fn toggle_focus(&mut self) {
        self.focus = match self.focus {
            Focus::Keys if self.value.is_some() => Focus::Value,
            _ => Focus::Keys,
        };
    }

    pub fn scroll_value(&mut self, delta: isize) {
        self.value_scroll = (self.value_scroll as isize + delta).max(0) as usize;
    }

    // -------------------------------------------------------------- filter

    pub fn start_filter(&mut self) {
        self.mode = Mode::Filter;
        self.focus = Focus::Keys;
    }

    pub fn filter_changed(&mut self) {
        if is_server_pattern(self.filter.value()) {
            return; // applied on Enter as a server-side MATCH
        }
        self.refresh_rows();
        if let Some(first_key) = self
            .rows
            .iter()
            .position(|row| matches!(row.kind, RowKind::Key { .. }))
        {
            self.selected = first_key;
        }
        self.on_selection_changed();
    }

    pub fn finish_filter(&mut self) {
        self.mode = Mode::Normal;
        if is_server_pattern(self.filter.value()) {
            self.server_pattern = self.filter.take();
            self.selected = 0;
            self.start_scan();
            self.set_info(format!("SCAN MATCH {}", self.server_pattern));
        }
    }

    pub fn cancel_filter(&mut self) {
        self.mode = Mode::Normal;
        self.filter.clear();
        self.refresh_rows();
    }

    /// Esc in normal mode: clear the local filter, then the server pattern.
    pub fn clear_filters(&mut self) {
        if !self.filter.is_empty() {
            self.filter.clear();
            self.refresh_rows();
        } else if self.server_pattern != "*" {
            self.server_pattern = "*".into();
            self.start_scan();
        }
    }

    // --------------------------------------------------------------- value

    pub fn fetch_value(&mut self, key: String) {
        self.pending_fetch = None;
        self.value_req += 1;
        let req = self.value_req;
        self.value_loading = true;
        let spawned = self.spawn(move |mut conn| async move {
            match client::fetch_value(&mut conn, &key).await {
                Ok(value) => Msg::Value { req, value },
                Err(err) => Msg::ValueFailed {
                    req,
                    error: format!("{err:#}"),
                },
            }
        });
        if !spawned {
            self.value_loading = false;
        }
    }

    /// `m`: load the next page of a collection.
    pub fn load_more(&mut self) {
        if self.page_loading {
            return;
        }
        let Some((key, ktype, cursor)) = self
            .value
            .as_ref()
            .and_then(|v| v.next.clone().map(|c| (v.key.clone(), v.ktype, c)))
        else {
            self.set_info("everything is already loaded");
            return;
        };
        let req = self.value_req;
        self.peek = Some(Peek::new(peek::page(&key, ktype, Some(&cursor))));
        self.page_loading = self.spawn(move |mut conn| async move {
            match client::fetch_page(&mut conn, &key, ktype, Some(cursor)).await {
                Ok((data, next)) => Msg::Page { req, data, next },
                Err(err) => Msg::ValueFailed {
                    req,
                    error: format!("{err:#}"),
                },
            }
        });
    }

    // -------------------------------------------------------------- writes

    fn guard_write(&mut self) -> bool {
        if self.readonly {
            self.set_error("read-only mode: writes are disabled");
            return false;
        }
        true
    }

    fn require_key(&mut self) -> Option<String> {
        let key = self.selected_key();
        if key.is_none() {
            self.set_error("select a key first");
        }
        key
    }

    pub fn request_delete(&mut self) {
        let Some(key) = self.require_key() else {
            return;
        };
        if self.guard_write() {
            self.modal = Some(Modal::ConfirmDelete { key });
        }
    }

    pub fn request_edit(&mut self) {
        let Some(key) = self.require_key() else {
            return;
        };
        if !self.guard_write() {
            return;
        }
        let current = match &self.value {
            Some(v) if v.key == key => match &v.data {
                ValueData::String(bytes) => Ok(lossy(bytes)),
                _ => Err(format!(
                    "inline editing supports strings only; use the console (:) for {}",
                    v.ktype.name()
                )),
            },
            _ => Err("value is still loading".to_string()),
        };
        let current = match current {
            Ok(text) => text,
            Err(err) => return self.set_error(err),
        };
        let text = if current.contains('\n') {
            match compact_json(&current) {
                Some(json) => json,
                None => {
                    self.set_error("multi-line value: edit it from the console (:)");
                    return;
                }
            }
        } else {
            current
        };
        self.modal = Some(Modal::Input {
            kind: InputKind::EditString { key },
            input: Input::new(text),
        });
    }

    pub fn request_ttl(&mut self) {
        let Some(key) = self.require_key() else {
            return;
        };
        if !self.guard_write() {
            return;
        }
        let ttl = self.keys.get(&key).map_or(-1, |m| m.ttl_ms);
        let current = if ttl > 0 {
            (ttl / 1000).max(1).to_string()
        } else {
            String::new()
        };
        self.modal = Some(Modal::Input {
            kind: InputKind::SetTtl { key },
            input: Input::new(current),
        });
    }

    pub fn request_rename(&mut self) {
        let Some(key) = self.require_key() else {
            return;
        };
        if self.guard_write() {
            self.modal = Some(Modal::Input {
                input: Input::new(key.clone()),
                kind: InputKind::Rename { key },
            });
        }
    }

    pub fn confirm_delete(&mut self, key: String) {
        if !self.guard_write() {
            return;
        }
        self.peek = Some(peek::delete(&key));
        self.spawn(move |mut conn| async move {
            match client::delete(&mut conn, &key).await {
                Ok(true) => Msg::Written {
                    message: format!("deleted {key}"),
                    effect: Effect::Deleted(key),
                },
                Ok(false) => Msg::Written {
                    message: format!("{key} was already gone"),
                    effect: Effect::Deleted(key),
                },
                Err(err) => write_failed(err),
            }
        });
    }

    pub fn submit_input(&mut self, kind: InputKind, value: String) {
        if !self.guard_write() {
            return;
        }
        match kind {
            InputKind::EditString { key } => {
                self.peek = Some(peek::set_string(&key, &value));
                self.peek_sticky = Some(key.clone());
                self.spawn(move |mut conn| async move {
                    match client::set_string(&mut conn, &key, &value).await {
                        Ok(()) => Msg::Written {
                            message: format!("saved {key}"),
                            effect: Effect::Reload(key),
                        },
                        Err(err) => write_failed(err),
                    }
                });
            }
            InputKind::SetTtl { key } => {
                let seconds = match parse_ttl(&value) {
                    Ok(seconds) => seconds,
                    Err(err) => {
                        self.set_error(err);
                        return;
                    }
                };
                self.peek = Some(peek::set_ttl(&key, seconds));
                self.peek_sticky = Some(key.clone());
                self.spawn(move |mut conn| async move {
                    match client::set_ttl(&mut conn, &key, seconds).await {
                        Ok(()) => Msg::Written {
                            message: match seconds {
                                Some(s) => format!("{key} expires in {s}s"),
                                None => format!("{key} no longer expires"),
                            },
                            effect: Effect::Reload(key),
                        },
                        Err(err) => write_failed(err),
                    }
                });
            }
            InputKind::Rename { key } => {
                let to = value.trim().to_string();
                if to.is_empty() || to == key {
                    return;
                }
                self.peek = Some(peek::rename(&key, &to));
                self.peek_sticky = Some(to.clone());
                self.spawn(move |mut conn| async move {
                    match client::rename(&mut conn, &key, &to).await {
                        Ok(()) => Msg::Written {
                            message: format!("renamed {key} → {to}"),
                            effect: Effect::Renamed { from: key, to },
                        },
                        Err(err) => write_failed(err),
                    }
                });
            }
        }
    }

    // ---------------------------------------------------------------- peek

    /// `c`: show / hide the redis-cli command bar.
    pub fn toggle_peek(&mut self) {
        self.show_peek = !self.show_peek;
        self.set_info(if self.show_peek {
            "showing redis-cli commands (c hides them)"
        } else {
            "redis-cli commands hidden (c shows them)"
        });
    }

    /// `y`: copy the last command to the clipboard.
    pub fn copy_peek(&mut self) {
        match self.peek.as_ref().map(|p| p.command.clone()) {
            Some(command) => {
                let how = clipboard::copy(&command);
                self.set_info(format!("{how}: {command}"));
            }
            None => self.set_error("no command to copy yet"),
        }
    }

    /// `C`: open the console with the last command, ready to tweak and run.
    pub fn edit_peek_in_console(&mut self) {
        let Some(command) = self.peek.as_ref().map(|p| p.command.clone()) else {
            self.set_error("no command to edit yet");
            return;
        };
        if command.starts_with("redis-cli") {
            self.set_error("that's a shell command; run it in your terminal (y copies it)");
            return;
        }
        self.open_console();
        self.console.input.set(command);
    }

    // ------------------------------------------------------------- console

    pub fn open_console(&mut self) {
        self.console.open = true;
        self.mode = Mode::Console;
    }

    pub fn close_console(&mut self) {
        self.console.open = false;
        self.mode = Mode::Normal;
    }

    pub fn console_history_prev(&mut self) {
        if let Some(line) = self.console.history.older().map(str::to_string) {
            self.console.input.set(line);
        }
    }

    pub fn console_history_next(&mut self) {
        match self.console.history.newer().map(str::to_string) {
            Some(line) => self.console.input.set(line),
            None => self.console.input.clear(),
        }
    }

    pub fn console_complete(&mut self) {
        if let Some(done) = console::complete(self.console.input.value()) {
            self.console.input.set(done);
        }
    }

    fn console_print(&mut self, line: impl Into<String>) {
        self.console.output.push(line.into());
        self.console.scroll = 0;
    }

    pub fn run_console(&mut self) {
        let taken = self.console.input.take();
        // Tolerate a vim-style leading ':' typed out of habit.
        let line = taken.trim_start().trim_start_matches(':').to_string();
        if line.trim().is_empty() {
            return;
        }
        self.console.history.push(&line);
        self.console_print(format!("❯ {line}"));

        let args = match console::parse_args(&line) {
            Ok(args) if !args.is_empty() => args,
            Ok(_) => return,
            Err(err) => return self.console_print(format!("(error) {err}")),
        };
        let name = args[0].to_uppercase();

        if name == "SELECT" {
            match args.get(1).and_then(|db| db.parse::<i64>().ok()) {
                Some(db) => {
                    self.switch_db(db);
                    self.console_print("OK");
                }
                None => self.console_print("(error) usage: SELECT <db>"),
            }
            return;
        }
        if let Some(reason) = console::blocked_reason(&name) {
            return self.console_print(format!("(error) {reason}"));
        }
        let writes = !console::is_read_only(&name);
        if writes && self.readonly {
            return self.console_print(format!("(error) read-only mode: {name} is not allowed"));
        }

        let spawned = self.spawn(move |mut conn| async move {
            let mut lines = match client::raw(&mut conn, &args).await {
                Ok(value) => format_reply(&value),
                Err(err) => vec![format!("(error) {err}")],
            };
            if writes {
                lines.push("(press r to refresh the key list)".into());
            }
            Msg::Console { lines }
        });
        if !spawned {
            self.console_print("(error) not connected");
        }
    }
}

fn write_failed(err: anyhow::Error) -> Msg {
    Msg::WriteFailed {
        error: format!("{err:#}"),
    }
}

/// A filter with glob characters is sent to the server as `SCAN MATCH`.
pub fn is_server_pattern(text: &str) -> bool {
    text.contains(['*', '?', '['])
}

/// Parses the TTL modal: empty / `-1` / `persist` remove the TTL.
pub fn parse_ttl(text: &str) -> Result<Option<i64>, String> {
    let text = text.trim();
    if text.is_empty() || text == "-1" || text.eq_ignore_ascii_case("persist") {
        return Ok(None);
    }
    match text.parse::<i64>() {
        Ok(secs) if secs > 0 => Ok(Some(secs)),
        _ => Err(format!(
            "invalid TTL '{text}': use a positive number of seconds"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ttl_parsing() {
        assert_eq!(parse_ttl(""), Ok(None));
        assert_eq!(parse_ttl(" -1 "), Ok(None));
        assert_eq!(parse_ttl("PERSIST"), Ok(None));
        assert_eq!(parse_ttl("60"), Ok(Some(60)));
        assert!(parse_ttl("0").is_err());
        assert!(parse_ttl("soon").is_err());
    }

    #[test]
    fn server_patterns() {
        assert!(is_server_pattern("user:*"));
        assert!(is_server_pattern("user:?"));
        assert!(!is_server_pattern("user"));
    }
}
