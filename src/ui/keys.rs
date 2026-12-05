//! Left pane: the key tree.

use std::collections::HashMap;

use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, List, ListItem, ListState, Paragraph};
use ratatui::Frame;

use super::theme;
use crate::app::{App, ConnState, Focus, Mode};
use crate::db::types::thousands;
use crate::db::{KeyMeta, KeyType};
use crate::tree::{Row, RowKind};

pub fn draw(frame: &mut Frame, app: &mut App, area: Rect) {
    let focused = app.focus == Focus::Keys && matches!(app.mode, Mode::Normal | Mode::Filter);

    let mut title = vec![
        Span::styled(" Keys ", theme::bold()),
        Span::styled(
            match app.matched {
                Some(n) => format!(
                    "{}/{} ",
                    thousands(n as u64),
                    thousands(app.keys.len() as u64)
                ),
                None => format!("{} ", thousands(app.keys.len() as u64)),
            },
            theme::dim(),
        ),
    ];
    if app.scanning {
        title.push(Span::styled(
            format!("{} scanning ", theme::spinner(app.tick)),
            Style::new().fg(Color::Yellow),
        ));
    }
    if app.server_pattern != "*" {
        title.push(Span::styled(
            format!("MATCH {} ", app.server_pattern),
            Style::new().fg(Color::Cyan),
        ));
    }

    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::border(focused))
        .title(Line::from(title));
    if app.mode == Mode::Filter || !app.filter.is_empty() {
        let mut spans = vec![
            Span::styled(" / ", theme::accent()),
            Span::raw(app.filter.value().to_string()),
        ];
        if app.mode == Mode::Filter {
            spans.push(Span::styled("█", Style::new().fg(theme::ACCENT)));
        }
        spans.push(Span::raw(" "));
        block = block.title_bottom(Line::from(spans));
    }

    let inner = block.inner(area);
    frame.render_widget(block, area);

    if app.rows.is_empty() {
        let message = if app.conn_state != ConnState::Connected {
            ""
        } else if app.scanning {
            "scanning…"
        } else if !app.filter.is_empty() {
            "no keys match the filter"
        } else {
            "no keys in this database"
        };
        frame.render_widget(
            Paragraph::new(message)
                .style(theme::dim())
                .alignment(Alignment::Center),
            inner,
        );
        return;
    }

    // Keep the selection inside the visible window; only that slice is rendered,
    // so huge keyspaces stay cheap to draw.
    let height = inner.height.max(1) as usize;
    app.selected = app.selected.min(app.rows.len() - 1);
    if app.selected < app.list_offset {
        app.list_offset = app.selected;
    } else if app.selected >= app.list_offset + height {
        app.list_offset = app.selected + 1 - height;
    }
    app.list_offset = app.list_offset.min(app.rows.len().saturating_sub(height));
    let end = (app.list_offset + height).min(app.rows.len());

    let items: Vec<ListItem> = app.rows[app.list_offset..end]
        .iter()
        .map(|row| ListItem::new(row_line(row, &app.keys)))
        .collect();
    let mut state = ListState::default().with_selected(Some(app.selected - app.list_offset));
    let list = List::new(items).highlight_style(theme::selected(focused));
    frame.render_stateful_widget(list, inner, &mut state);
}

fn row_line(row: &Row, keys: &HashMap<String, KeyMeta>) -> Line<'static> {
    let indent = Span::raw("  ".repeat(row.depth));
    match &row.kind {
        RowKind::Folder {
            count, expanded, ..
        } => Line::from(vec![
            indent,
            Span::styled(if *expanded { "▾ " } else { "▸ " }, theme::accent()),
            Span::styled(row.label.clone(), theme::bold()),
            Span::styled(format!(" ({})", thousands(*count as u64)), theme::dim()),
        ]),
        RowKind::Key { name } => {
            let ktype = keys.get(name).map_or(KeyType::Other, |m| m.ktype);
            Line::from(vec![
                indent,
                Span::styled(ktype.badge(), theme::type_badge(ktype)),
                Span::raw(" "),
                Span::raw(row.label.clone()),
            ])
        }
    }
}
