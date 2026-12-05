//! redpeek — a lightweight terminal UI for Redis.
//!
//! The crate is split in layers:
//! - [`db`]: everything that talks to Redis (no UI knowledge).
//! - [`tree`], [`console`], [`input`], [`peek`]: pure, unit-tested logic.
//! - [`app`]: application state and the operations that mutate it.
//! - [`keymap`]: translates key presses into [`app::App`] operations.
//! - [`ui`]: stateless-ish rendering of [`app::App`] with ratatui.

pub mod app;
pub mod cli;
pub mod clipboard;
pub mod config;
pub mod console;
pub mod db;
pub mod input;
pub mod keymap;
pub mod peek;
pub mod tree;
pub mod ui;

use std::time::Duration;

use anyhow::Result;
use crossterm::event::{Event, EventStream};
use futures::StreamExt;
use ratatui::DefaultTerminal;
use tokio::sync::mpsc::{self, UnboundedReceiver};
use tokio::time::MissedTickBehavior;

use crate::app::{App, Msg};
use crate::cli::Cli;
use crate::config::Config;
use crate::console::History;

const TICK: Duration = Duration::from_millis(100);

/// Entry point used by the binary: resolves config, connects and runs the UI loop.
pub async fn run(cli: Cli) -> Result<()> {
    let config_path = cli.config.clone().or_else(config::default_path);
    let config = Config::load(config_path.as_deref())?;

    let mut target = config.resolve(cli.url.as_deref(), cli.profile.as_deref())?;
    if let Some(db) = cli.db {
        target.db = Some(db);
    }
    let separator = cli
        .separator
        .clone()
        .unwrap_or_else(|| config.separator.clone());
    let history = History::load(config::config_dir().map(|dir| dir.join("history")));

    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut app = App::new(config, target, cli.readonly, separator, tx, history);
    app.connect();

    let mut terminal = ratatui::init();
    let result = event_loop(&mut terminal, &mut app, &mut rx).await;
    ratatui::restore();

    // Losing the console history is not worth failing the exit for.
    let _ = app.console.history.save();
    result
}

async fn event_loop(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    rx: &mut UnboundedReceiver<Msg>,
) -> Result<()> {
    let mut events = EventStream::new();
    let mut ticker = tokio::time::interval(TICK);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);

    while !app.should_quit {
        terminal.draw(|frame| ui::draw(frame, app))?;

        tokio::select! {
            maybe_event = events.next() => match maybe_event {
                Some(Ok(Event::Key(key))) => keymap::handle_key(app, key),
                Some(Ok(_)) => {} // resize, focus, paste... just redraw
                Some(Err(err)) => return Err(err.into()),
                None => break,
            },
            Some(msg) = rx.recv() => {
                app.handle_msg(msg);
                // Drain whatever else is queued so we redraw once per burst.
                while let Ok(msg) = rx.try_recv() {
                    app.handle_msg(msg);
                }
            },
            _ = ticker.tick() => app.on_tick(),
        }
    }
    Ok(())
}
