//! Rendering. Each submodule draws one region of the screen.

mod console;
mod footer;
mod header;
mod help;
mod keys;
mod modal;
mod peek;
pub mod theme;
mod value;

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::Frame;

use crate::app::{App, Mode};

pub fn draw(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    let console_height = if app.console.open {
        (area.height / 2).clamp(5, 14)
    } else {
        0
    };
    let peek_height = u16::from(app.show_peek && app.peek.is_some() && !app.console.open);
    let [header_area, body, console_area, peek_area, footer_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(console_height),
        Constraint::Length(peek_height),
        Constraint::Length(1),
    ])
    .areas(area);
    let [keys_area, value_area] =
        Layout::horizontal([Constraint::Percentage(38), Constraint::Percentage(62)]).areas(body);

    header::draw(frame, app, header_area);
    keys::draw(frame, app, keys_area);
    value::draw(frame, app, value_area);
    if console_height > 0 {
        console::draw(frame, app, console_area);
    }
    if peek_height > 0 {
        peek::draw(frame, app, peek_area);
    }
    footer::draw(frame, app, footer_area);

    if app.mode == Mode::Help {
        help::draw(frame, area);
    }
    if app.modal.is_some() {
        modal::draw(frame, app, area);
    }
}

/// A rect of at most `width` x `height` centered inside `area`.
pub(crate) fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

/// Pads or truncates `text` to exactly `width` chars.
pub(crate) fn fit(text: &str, width: usize) -> String {
    let len = text.chars().count();
    if len <= width {
        format!("{text}{}", " ".repeat(width - len))
    } else if width == 0 {
        String::new()
    } else {
        let mut out: String = text.chars().take(width - 1).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_pads_and_truncates() {
        assert_eq!(fit("ab", 4), "ab  ");
        assert_eq!(fit("abcdef", 4), "abc…");
        assert_eq!(fit("abc", 0), "");
    }

    #[test]
    fn centered_stays_inside() {
        let outer = Rect::new(0, 0, 10, 4);
        assert_eq!(centered(outer, 20, 2), Rect::new(0, 1, 10, 2));
    }
}
