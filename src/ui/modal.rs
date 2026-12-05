//! Popups: delete confirmation, text input and profile picker.

use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, List, ListItem, ListState, Paragraph};
use ratatui::Frame;

use super::{centered, theme};
use crate::app::{App, Modal};

pub fn draw(frame: &mut Frame, app: &App, area: Rect) {
    let Some(modal) = &app.modal else {
        return;
    };
    match modal {
        Modal::ConfirmDelete { key } => {
            let rect = centered(area, 60, 7);
            let block = popup(" Delete key ");
            let inner = block.inner(rect);
            frame.render_widget(Clear, rect);
            frame.render_widget(block, rect);
            let text = vec![
                Line::from("This permanently deletes"),
                Line::from(Span::styled(key.clone(), theme::bold())),
                Line::default(),
                Line::from(vec![
                    Span::styled("y", theme::accent()),
                    Span::raw(" delete   "),
                    Span::styled("n / esc", theme::accent()),
                    Span::raw(" cancel"),
                ]),
            ];
            frame.render_widget(Paragraph::new(text).alignment(Alignment::Center), inner);
        }
        Modal::Input { kind, input } => {
            let rect = centered(area, 80.min(area.width.saturating_sub(4)), 6);
            let block = popup(&kind.title());
            let inner = block.inner(rect);
            frame.render_widget(Clear, rect);
            frame.render_widget(block, rect);
            let [field, _, hint] = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .areas(inner);
            let (text, cursor) = input.visible(field.width.saturating_sub(1) as usize);
            frame.render_widget(Paragraph::new(text), field);
            frame.render_widget(Paragraph::new(kind.hint()).style(theme::dim()), hint);
            frame.set_cursor_position((field.x + cursor as u16, field.y));
        }
        Modal::Profiles { names, selected } => {
            let height = (names.len() as u16 + 2).min(area.height.saturating_sub(2));
            let rect = centered(area, 70, height);
            let block = popup(" Connection profiles · enter connect · esc close ");
            let inner = block.inner(rect);
            frame.render_widget(Clear, rect);
            frame.render_widget(block, rect);
            let items: Vec<ListItem> = names
                .iter()
                .map(|name| {
                    let mut spans = vec![Span::styled(format!("{name:<14}"), theme::bold())];
                    if let Some(profile) = app.config.profiles.get(name) {
                        spans.push(Span::styled(profile.url.clone(), theme::dim()));
                        if profile.readonly {
                            spans.push(Span::styled("  read-only", theme::error()));
                        }
                    }
                    if *name == app.target.name {
                        spans.push(Span::styled("  ● current", theme::accent()));
                    }
                    ListItem::new(Line::from(spans))
                })
                .collect();
            let mut state = ListState::default().with_selected(Some(*selected));
            frame.render_stateful_widget(
                List::new(items).highlight_style(theme::selected(true)),
                inner,
                &mut state,
            );
        }
    }
}

fn popup(title: &str) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::border(true))
        .title(Span::styled(title.to_string(), theme::bold()))
}
