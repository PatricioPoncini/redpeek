//! `?` overlay listing every shortcut, so nothing has to be memorized.

use ratatui::layout::Rect;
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
            ("q  ctrl-c", "quit"),
        ],
    ),
];

pub fn draw(frame: &mut Frame, area: Rect) {
    let mut lines = Vec::new();
    for (i, (section, bindings)) in SECTIONS.iter().enumerate() {
        if i > 0 {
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
    let height = lines.len() as u16 + 2;
    let rect = centered(area, 66, height);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::border(true))
        .title(Span::styled(" Help · any key closes ", theme::bold()));
    frame.render_widget(Clear, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
}
