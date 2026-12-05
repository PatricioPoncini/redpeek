use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use super::theme;
use crate::app::{App, Focus, Mode, StatusKind};

pub fn draw(frame: &mut Frame, app: &App, area: Rect) {
    let line = match &app.status {
        Some(status) => {
            let style = match status.kind {
                StatusKind::Info => theme::accent(),
                StatusKind::Error => theme::error(),
            };
            Line::from(Span::styled(format!(" {}", status.text), style))
        }
        None => hints(app, area.width as usize),
    };
    frame.render_widget(Paragraph::new(line), area);
}

fn hints(app: &App, width: usize) -> Line<'static> {
    let pairs: &[(&str, &str)] = match (app.mode, app.focus) {
        (Mode::Filter, _) => &[
            ("type", "fuzzy filter"),
            ("user:*", "server MATCH"),
            ("enter", "apply"),
            ("esc", "clear"),
        ],
        (Mode::Console, _) => &[
            ("enter", "run"),
            ("↑↓", "history"),
            ("tab", "complete"),
            ("pgup/dn", "scroll"),
            ("ctrl-l", "clear"),
            ("esc", "close"),
        ],
        (_, Focus::Value) => &[
            ("j/k", "scroll"),
            ("m", "load more"),
            ("e", "edit"),
            ("t", "ttl"),
            ("d", "delete"),
            ("h/esc", "back"),
            ("?", "help"),
        ],
        _ => &[
            ("j/k", "move"),
            ("enter", "open"),
            ("/", "filter"),
            (":", "console"),
            ("d", "del"),
            ("e", "edit"),
            ("t", "ttl"),
            ("R", "rename"),
            ("0-9", "db"),
            ("p", "profiles"),
            ("?", "help"),
            ("q", "quit"),
        ],
    };
    let shown = fit_hints(pairs, width);
    let mut spans = vec![Span::raw(" ")];
    for (i, (key, desc)) in shown.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(" · ", theme::dim()));
        }
        spans.push(Span::styled(key.to_string(), theme::accent()));
        spans.push(Span::styled(format!(" {desc}"), theme::dim()));
    }
    Line::from(spans)
}

/// Drops whole hints from the middle until the line fits, always keeping the
/// `?` help hint (and anything after it) so the user can find every shortcut.
fn fit_hints<'a>(pairs: &[(&'a str, &'a str)], width: usize) -> Vec<(&'a str, &'a str)> {
    let len = |p: &[(&str, &str)]| -> usize {
        1 + p
            .iter()
            .map(|(k, d)| k.chars().count() + 1 + d.chars().count())
            .sum::<usize>()
            + 3 * p.len().saturating_sub(1)
    };
    let tail_at = pairs
        .iter()
        .position(|(k, _)| *k == "?")
        .unwrap_or(pairs.len());
    let (head, tail) = pairs.split_at(tail_at);
    let mut head = head.to_vec();
    loop {
        let candidate: Vec<_> = head.iter().chain(tail).copied().collect();
        if len(&candidate) <= width || head.is_empty() {
            return candidate;
        }
        head.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::fit_hints;

    const PAIRS: &[(&str, &str)] = &[
        ("j/k", "move"),
        ("/", "filter"),
        ("?", "help"),
        ("q", "quit"),
    ];

    #[test]
    fn keeps_everything_when_wide() {
        assert_eq!(fit_hints(PAIRS, 200).len(), 4);
    }

    #[test]
    fn drops_middle_but_keeps_help() {
        let shown = fit_hints(PAIRS, 30);
        assert_eq!(shown, vec![("j/k", "move"), ("?", "help"), ("q", "quit")]);
    }
}
