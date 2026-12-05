//! `?` overlay listing every shortcut, so nothing has to be memorized.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph};
use ratatui::Frame;

use super::{centered, fit, theme};

const SECTIONS: &[(&str, &[(&str, &str)])] = &[
    (
        "Navigation",
        &[
            ("j / k  ↑ / ↓", "move selection or scroll the value"),
            ("g / G", "first / last"),
            ("ctrl-d / ctrl-u", "page down / up"),
            ("enter", "toggle folder · open key"),
            ("l / →   h / ←", "expand / collapse (or go to parent)"),
            ("space", "toggle folder"),
            ("tab", "switch between keys and value"),
        ],
    ),
    (
        "Search",
        &[
            ("/", "fuzzy filter loaded keys"),
            ("/ user:*  enter", "server-side SCAN MATCH pattern"),
            ("esc", "clear filter, then pattern"),
            ("r", "rescan (and reconnect if needed)"),
        ],
    ),
    (
        "Keys",
        &[
            ("m", "load more items of a big collection"),
            ("e", "edit string value (keeps TTL)"),
            ("t", "set / remove TTL"),
            ("R", "rename key"),
            ("d", "delete key (asks first)"),
        ],
    ),
    (
        "Connection",
        &[
            ("0 … 9", "switch database"),
            ("p", "pick a connection profile"),
            (":", "console: run any Redis command"),
            ("c", "show / hide the redis-cli command bar"),
            ("y", "copy the shown command"),
            ("C", "edit the shown command in the console"),
            ("q  ctrl-c", "quit"),
        ],
    ),
];

const COLUMN_WIDTH: u16 = 64;

fn section_lines(
    sections: &[(&'static str, &'static [(&'static str, &'static str)])],
    gap: bool,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for (i, (section, bindings)) in sections.iter().enumerate() {
        if i > 0 && gap {
            lines.push(Line::default());
        }
        lines.push(Line::from(Span::styled(*section, theme::accent())));
        for (keys, desc) in *bindings {
            lines.push(Line::from(vec![
                Span::styled(format!("  {}", fit(keys, 18)), theme::bold()),
                Span::raw(*desc),
            ]));
        }
    }
    lines
}

/// Draws the help in one column when it fits, otherwise in two side by side
/// (or, on small terminals, one compact column without blank lines).
pub fn draw(frame: &mut Frame, area: Rect) {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::border(true))
        .title(Span::styled(" Help · any key closes ", theme::bold()));

    let single = section_lines(SECTIONS, true);
    let fits_single = single.len() as u16 + 2 <= area.height;
    let fits_double = area.width >= COLUMN_WIDTH * 2 + 3;

    if fits_single || !fits_double {
        let lines = if fits_single {
            single
        } else {
            section_lines(SECTIONS, false)
        };
        let rect = centered(area, COLUMN_WIDTH + 2, lines.len() as u16 + 2);
        frame.render_widget(Clear, rect);
        frame.render_widget(Paragraph::new(lines).block(block), rect);
        return;
    }

    let (left, right) = SECTIONS.split_at(SECTIONS.len().div_ceil(2));
    let (left, right) = (section_lines(left, true), section_lines(right, true));
    let height = left.len().max(right.len()) as u16 + 2;
    let rect = centered(area, COLUMN_WIDTH * 2 + 3, height);
    frame.render_widget(Clear, rect);
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    let [l, r] = Layout::horizontal([Constraint::Length(COLUMN_WIDTH + 1), Constraint::Fill(1)])
        .areas(inner);
    frame.render_widget(Paragraph::new(left), l);
    frame.render_widget(Paragraph::new(right), r);
}
