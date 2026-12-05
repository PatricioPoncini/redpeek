//! Bottom panel: embedded redis-cli style console.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Paragraph};
use ratatui::Frame;

use super::theme;
use crate::app::{App, Mode};

const PROMPT: &str = "❯ ";

pub fn draw(frame: &mut Frame, app: &mut App, area: Rect) {
    let focused = app.mode == Mode::Console;
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::border(focused))
        .title(Line::from(vec![
            Span::styled(" Console ", theme::bold()),
            Span::styled(
                if app.readonly { "read-only " } else { "" },
                Style::new().fg(Color::Yellow),
            ),
        ]));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let [output_area, input_area] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(inner);

    // Output: newest lines at the bottom, PageUp scrolls back.
    let height = output_area.height as usize;
    let total = app.console.output.len();
    app.console.scroll = app.console.scroll.min(total.saturating_sub(height));
    let end = total - app.console.scroll;
    let start = end.saturating_sub(height);
    let lines: Vec<Line> = app.console.output[start..end]
        .iter()
        .map(|line| {
            let style = if line.starts_with(PROMPT) {
                theme::accent()
            } else if line.starts_with("(error)") {
                theme::error()
            } else if line.starts_with("(press") {
                theme::dim()
            } else {
                Style::new()
            };
            Line::from(Span::styled(line.clone(), style))
        })
        .collect();
    if lines.is_empty() {
        frame.render_widget(
            Paragraph::new("type any Redis command, e.g. HGETALL user:1 · tab completes")
                .style(theme::dim()),
            output_area,
        );
    } else {
        frame.render_widget(Paragraph::new(lines), output_area);
    }

    // Input line with a real terminal cursor.
    let prompt_width = PROMPT.chars().count();
    let (text, cursor) = app
        .console
        .input
        .visible((input_area.width as usize).saturating_sub(prompt_width + 1));
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(PROMPT, theme::accent()),
            Span::raw(text),
        ])),
        input_area,
    );
    if focused {
        frame.set_cursor_position((input_area.x + (prompt_width + cursor) as u16, input_area.y));
    }
}
