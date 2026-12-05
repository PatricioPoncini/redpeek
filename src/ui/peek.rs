//! The redis-cli bar: the command equivalent to the last action.

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use super::{fit, theme};
use crate::app::App;

const LABEL: &str = " redis-cli ❯ ";
/// Shell commands (e.g. `redis-cli -h …`) get a prompt instead of the label.
const SHELL_LABEL: &str = " $ ";
const KEYS_HINT: &str = "  y copy · C edit";

pub fn draw(frame: &mut Frame, app: &App, area: Rect) {
    let Some(peek) = &app.peek else {
        return;
    };
    let width = area.width as usize;
    let label_text = if peek.command.starts_with("redis-cli") {
        SHELL_LABEL
    } else {
        LABEL
    };
    let label = label_text.chars().count();
    let hint = if width > 70 { KEYS_HINT } else { "" };
    let room = width.saturating_sub(label + hint.chars().count());

    let command_len = peek.command.chars().count();
    let command = if command_len > room {
        fit(&peek.command, room)
    } else {
        peek.command.clone()
    };

    let mut spans = vec![
        Span::styled(label_text, theme::dim()),
        Span::styled(
            command.clone(),
            Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        ),
    ];
    let mut used = command.chars().count();
    let related = peek.related.join(" · ");
    if !related.is_empty() && used + 5 < room {
        let shown = fit(&format!("   {related}"), room - used);
        used += shown.chars().count();
        spans.push(Span::styled(shown.trim_end().to_string(), theme::dim()));
        used = used.min(room);
    }
    if !hint.is_empty() {
        let pad = room.saturating_sub(used);
        spans.push(Span::raw(" ".repeat(pad)));
        spans.push(Span::styled(hint, theme::dim()));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}
