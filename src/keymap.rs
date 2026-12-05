//! Key bindings: maps key presses to [`App`] operations depending on the mode.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::app::{App, Focus, Modal, Mode, PAGE_JUMP};

pub fn handle_key(app: &mut App, key: KeyEvent) {
    if key.kind == KeyEventKind::Release {
        return;
    }
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    if ctrl && key.code == KeyCode::Char('c') {
        app.should_quit = true;
        return;
    }
    if let Some(modal) = app.modal.take() {
        handle_modal(app, modal, key);
        return;
    }
    match app.mode {
        Mode::Help => app.mode = Mode::Normal,
        Mode::Filter => handle_filter(app, key),
        Mode::Console => handle_console(app, key),
        Mode::Normal => handle_normal(app, key),
    }
}

fn handle_modal(app: &mut App, modal: Modal, key: KeyEvent) {
    match modal {
        Modal::ConfirmDelete { key: name } => match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') => app.confirm_delete(name),
            KeyCode::Char('n') | KeyCode::Char('q') | KeyCode::Esc => {}
            _ => app.modal = Some(Modal::ConfirmDelete { key: name }),
        },
        Modal::Input { kind, mut input } => match key.code {
            KeyCode::Esc => {}
            KeyCode::Enter => app.submit_input(kind, input.value().to_string()),
            _ => {
                input.handle_key(key);
                app.modal = Some(Modal::Input { kind, input });
            }
        },
        Modal::Profiles {
            names,
            mut selected,
        } => match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {}
            KeyCode::Enter => {
                if let Some(name) = names.get(selected).cloned() {
                    app.choose_profile(&name);
                }
            }
            code => {
                match code {
                    KeyCode::Down | KeyCode::Char('j') => {
                        selected = (selected + 1).min(names.len().saturating_sub(1));
                    }
                    KeyCode::Up | KeyCode::Char('k') => selected = selected.saturating_sub(1),
                    _ => {}
                }
                app.modal = Some(Modal::Profiles { names, selected });
            }
        },
    }
}

fn handle_normal(app: &mut App, key: KeyEvent) {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    match key.code {
        KeyCode::Char('q') => app.should_quit = true,
        KeyCode::Char('?') => app.mode = Mode::Help,
        KeyCode::Char('/') => app.start_filter(),
        KeyCode::Char(':') => app.open_console(),
        KeyCode::Char('r') => app.rescan(),
        KeyCode::Char('p') => app.open_profiles(),
        KeyCode::Char('d') if !ctrl => app.request_delete(),
        KeyCode::Char('e') => app.request_edit(),
        KeyCode::Char('t') => app.request_ttl(),
        KeyCode::Char('R') => app.request_rename(),
        KeyCode::Char('m') => app.load_more(),
        KeyCode::Char('c') if !ctrl => app.toggle_peek(),
        KeyCode::Char('y') => app.copy_peek(),
        KeyCode::Char('C') => app.edit_peek_in_console(),
        KeyCode::Char(c) if c.is_ascii_digit() && !ctrl => app.switch_db(i64::from(c as u8 - b'0')),
        KeyCode::Tab | KeyCode::BackTab => app.toggle_focus(),
        KeyCode::Esc if app.focus == Focus::Value => app.focus = Focus::Keys,
        KeyCode::Esc => app.clear_filters(),
        _ => match app.focus {
            Focus::Keys => handle_keys_pane(app, key, ctrl),
            Focus::Value => handle_value_pane(app, key, ctrl),
        },
    }
}

fn handle_keys_pane(app: &mut App, key: KeyEvent, ctrl: bool) {
    match key.code {
        KeyCode::Down | KeyCode::Char('j') => app.move_selection(1),
        KeyCode::Up | KeyCode::Char('k') => app.move_selection(-1),
        KeyCode::Home | KeyCode::Char('g') => app.select_first(),
        KeyCode::End | KeyCode::Char('G') => app.select_last(),
        KeyCode::PageDown => app.move_selection(PAGE_JUMP),
        KeyCode::PageUp => app.move_selection(-PAGE_JUMP),
        KeyCode::Char('d') if ctrl => app.move_selection(PAGE_JUMP),
        KeyCode::Char('u') if ctrl => app.move_selection(-PAGE_JUMP),
        KeyCode::Enter => app.activate(),
        KeyCode::Right | KeyCode::Char('l') => app.expand(),
        KeyCode::Left | KeyCode::Char('h') => app.collapse(),
        KeyCode::Char(' ') => app.toggle_folder(),
        _ => {}
    }
}

fn handle_value_pane(app: &mut App, key: KeyEvent, ctrl: bool) {
    match key.code {
        KeyCode::Down | KeyCode::Char('j') => app.scroll_value(1),
        KeyCode::Up | KeyCode::Char('k') => app.scroll_value(-1),
        KeyCode::PageDown => app.scroll_value(PAGE_JUMP),
        KeyCode::PageUp => app.scroll_value(-PAGE_JUMP),
        KeyCode::Char('d') if ctrl => app.scroll_value(PAGE_JUMP),
        KeyCode::Char('u') if ctrl => app.scroll_value(-PAGE_JUMP),
        KeyCode::Home | KeyCode::Char('g') => app.value_scroll = 0,
        KeyCode::End | KeyCode::Char('G') => app.value_scroll = usize::MAX / 2,
        KeyCode::Left | KeyCode::Char('h') => app.focus = Focus::Keys,
        _ => {}
    }
}

fn handle_filter(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Esc => app.cancel_filter(),
        KeyCode::Enter => app.finish_filter(),
        KeyCode::Down => app.move_selection(1),
        KeyCode::Up => app.move_selection(-1),
        _ => {
            if app.filter.handle_key(key) {
                app.filter_changed();
            }
        }
    }
}

fn handle_console(app: &mut App, key: KeyEvent) {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    match key.code {
        KeyCode::Esc => app.close_console(),
        KeyCode::Enter => app.run_console(),
        KeyCode::Up => app.console_history_prev(),
        KeyCode::Down => app.console_history_next(),
        KeyCode::Tab => app.console_complete(),
        KeyCode::PageUp => app.console.scroll += 5,
        KeyCode::PageDown => app.console.scroll = app.console.scroll.saturating_sub(5),
        KeyCode::Char('l') if ctrl => app.console.output.clear(),
        _ => {
            app.console.input.handle_key(key);
        }
    }
}
