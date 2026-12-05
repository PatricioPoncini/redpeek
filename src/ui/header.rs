use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use super::theme;
use crate::app::{App, ConnState};
use crate::db::types::thousands;

pub fn draw(frame: &mut Frame, app: &App, area: Rect) {
    let mut spans = vec![
        Span::styled(" redpeek ", Style::new().fg(Color::Black).bg(theme::ACCENT)),
        Span::raw(" "),
    ];

    match &app.conn_state {
        ConnState::Connecting => spans.push(Span::styled(
            format!(
                "{} connecting to {}…",
                theme::spinner(app.tick),
                app.target.url
            ),
            Style::new().fg(Color::Yellow),
        )),
        ConnState::Failed(err) => {
            spans.push(Span::styled(format!("✗ {err}"), theme::error()));
            spans.push(Span::styled("  (r to retry · p profiles)", theme::dim()));
        }
        ConnState::Connected => {
            spans.push(Span::styled(app.target.name.clone(), theme::bold()));
            spans.push(Span::styled(" · ", theme::dim()));
            spans.push(Span::raw(app.addr.clone()));
            spans.push(Span::styled(" · ", theme::dim()));
            spans.push(Span::styled(
                format!("db{}", app.db),
                Style::new().fg(Color::Cyan),
            ));
            if let Some(size) = app.dbsize {
                spans.push(Span::styled(" · ", theme::dim()));
                spans.push(Span::raw(format!(
                    "{} {}",
                    thousands(size),
                    if size == 1 { "key" } else { "keys" }
                )));
            }
        }
    }

    if app.readonly {
        spans.push(Span::raw("  "));
        spans.push(Span::styled(
            " READ-ONLY ",
            Style::new().fg(Color::Black).bg(Color::Yellow),
        ));
    }

    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}
