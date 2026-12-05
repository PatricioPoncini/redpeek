//! Right pane: the selected key's value, rendered by type.

use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Paragraph};
use ratatui::Frame;

use super::{fit, theme};
use crate::app::{App, Focus, Mode};
use crate::db::format::{lossy, pretty_json};
use crate::db::types::{format_bytes, format_ttl, thousands};
use crate::db::{LoadedValue, ValueData};

pub fn draw(frame: &mut Frame, app: &mut App, area: Rect) {
    let focused = app.focus == Focus::Value && app.mode == Mode::Normal;
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::border(focused));

    let Some(value) = &app.value else {
        let message = if app.value_loading {
            "loading…"
        } else {
            "select a key to inspect it"
        };
        let block = block.title(Span::styled(" Value ", theme::bold()));
        let inner = block.inner(area);
        frame.render_widget(block, area);
        frame.render_widget(
            Paragraph::new(message)
                .style(theme::dim())
                .alignment(Alignment::Center),
            inner,
        );
        return;
    };

    let block = block
        .title(title(value, app.value_loading))
        .title_bottom(footer(value, app.page_loading));
    let inner = block.inner(area);
    let lines = body(value, inner.width as usize);

    // Clamp here: only the renderer knows how many lines there are.
    let max_scroll = lines.len().saturating_sub(inner.height as usize);
    app.value_scroll = app.value_scroll.min(max_scroll);
    let scroll = u16::try_from(app.value_scroll).unwrap_or(u16::MAX);

    frame.render_widget(block, area);
    frame.render_widget(Paragraph::new(lines).scroll((scroll, 0)), inner);
}

fn title(value: &LoadedValue, loading: bool) -> Line<'static> {
    let mut spans = vec![
        Span::styled(format!(" {} ", value.key), theme::bold()),
        Span::styled(
            format!("{} ", value.ktype.name().to_uppercase()),
            theme::type_badge(value.ktype),
        ),
        Span::styled("· TTL ", theme::dim()),
        Span::raw(format_ttl(value.ttl_ms)),
    ];
    if let Some(memory) = value.memory {
        spans.push(Span::styled(" · ", theme::dim()));
        spans.push(Span::raw(format_bytes(memory)));
    }
    if let Some(length) = value.length {
        let unit = if matches!(value.data, ValueData::String(_)) {
            "chars"
        } else {
            "items"
        };
        spans.push(Span::styled(" · ", theme::dim()));
        spans.push(Span::raw(format!("{} {unit}", thousands(length))));
    }
    if loading {
        spans.push(Span::styled(" ⟳", Style::new().fg(Color::Yellow)));
    }
    spans.push(Span::raw(" "));
    Line::from(spans)
}

fn footer(value: &LoadedValue, page_loading: bool) -> Line<'static> {
    if value.next.is_none() {
        return Line::default();
    }
    let loaded = thousands(value.data.loaded() as u64);
    let text = match (page_loading, value.length) {
        (true, _) => " loading more… ".to_string(),
        (false, Some(total)) => format!(" {loaded} of {} loaded · m: load more ", thousands(total)),
        (false, None) => format!(" {loaded} loaded · m: load more "),
    };
    Line::from(Span::styled(text, Style::new().fg(Color::Yellow)))
}

fn body(value: &LoadedValue, width: usize) -> Vec<Line<'static>> {
    let width = width.max(8);
    match &value.data {
        ValueData::String(bytes) => string_lines(bytes, width),
        ValueData::Json(text) => {
            let text = pretty_json(text).unwrap_or_else(|| text.clone());
            wrap(&text, width).into_iter().map(Line::from).collect()
        }
        ValueData::Hash(pairs) => {
            let left = pairs
                .iter()
                .map(|(f, _)| f.chars().count())
                .max()
                .unwrap_or(0);
            two_columns(
                pairs.iter().map(|(f, v)| (f.clone(), v.as_str())),
                left.clamp(4, 32).min(width / 3),
                width,
                theme::type_badge(value.ktype),
            )
        }
        ValueData::List(items) => {
            let left = items.len().saturating_sub(1).to_string().len();
            two_columns(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (i.to_string(), v.as_str())),
                left,
                width,
                theme::dim(),
            )
        }
        ValueData::ZSet(members) => {
            let scores: Vec<String> = members.iter().map(|(_, s)| format_score(*s)).collect();
            let left = scores
                .iter()
                .map(String::len)
                .max()
                .unwrap_or(1)
                .min(width / 3);
            two_columns(
                scores
                    .into_iter()
                    .zip(members.iter().map(|(m, _)| m.as_str())),
                left,
                width,
                theme::type_badge(value.ktype),
            )
        }
        ValueData::Set(members) => members
            .iter()
            .flat_map(|m| {
                wrap(m, width.saturating_sub(2))
                    .into_iter()
                    .enumerate()
                    .map(|(i, line)| {
                        let bullet = if i == 0 { "• " } else { "  " };
                        Line::from(vec![
                            Span::styled(bullet, theme::type_badge(value.ktype)),
                            Span::raw(line),
                        ])
                    })
                    .collect::<Vec<_>>()
            })
            .collect(),
        ValueData::Stream(entries) => {
            let mut lines = Vec::new();
            for entry in entries {
                lines.push(Line::from(Span::styled(
                    entry.id.clone(),
                    theme::type_badge(value.ktype),
                )));
                let left = entry
                    .fields
                    .iter()
                    .map(|(f, _)| f.chars().count())
                    .max()
                    .unwrap_or(0);
                lines.extend(two_columns(
                    entry
                        .fields
                        .iter()
                        .map(|(f, v)| (format!("  {f}"), v.as_str())),
                    (left + 2).min(width / 3),
                    width,
                    theme::bold(),
                ));
            }
            if lines.is_empty() {
                lines.push(Line::from(Span::styled("(empty stream)", theme::dim())));
            }
            lines
        }
        ValueData::Missing => vec![Line::from(Span::styled(
            "this key no longer exists — press r to refresh",
            theme::error(),
        ))],
        ValueData::Unsupported(reason) => {
            vec![Line::from(Span::styled(reason.clone(), theme::dim()))]
        }
    }
}

fn string_lines(bytes: &[u8], width: usize) -> Vec<Line<'static>> {
    let text = lossy(bytes);
    let mut lines = Vec::new();
    if std::str::from_utf8(bytes).is_err() {
        lines.push(Line::from(Span::styled(
            format!(
                "(binary data, {} — invalid UTF-8 shown as �)",
                format_bytes(bytes.len() as u64)
            ),
            theme::dim(),
        )));
    }
    match pretty_json(&text) {
        Some(json) => {
            lines.push(Line::from(Span::styled("JSON", theme::dim())));
            lines.extend(wrap(&json, width).into_iter().map(json_line));
        }
        None => lines.extend(wrap(&text, width).into_iter().map(Line::from)),
    }
    if text.is_empty() {
        lines.push(Line::from(Span::styled("(empty string)", theme::dim())));
    }
    lines
}

/// Light JSON highlighting: keys in cyan, the rest plain.
fn json_line(line: String) -> Line<'static> {
    let trimmed = line.trim_start();
    if trimmed.starts_with('"') {
        if let Some(colon) = line.find("\": ") {
            let (key, rest) = line.split_at(colon + 1);
            return Line::from(vec![
                Span::styled(key.to_string(), Style::new().fg(Color::Cyan)),
                Span::raw(rest.to_string()),
            ]);
        }
    }
    Line::from(line)
}

/// `left │ right` rows; long right values wrap under themselves.
fn two_columns<'a>(
    rows: impl Iterator<Item = (String, &'a str)>,
    left_width: usize,
    width: usize,
    left_style: Style,
) -> Vec<Line<'static>> {
    let right_width = width.saturating_sub(left_width + 3).max(1);
    let mut lines = Vec::new();
    for (left, right) in rows {
        for (i, chunk) in wrap(right, right_width).into_iter().enumerate() {
            let label = if i == 0 {
                fit(&left, left_width)
            } else {
                " ".repeat(left_width)
            };
            lines.push(Line::from(vec![
                Span::styled(label, left_style),
                Span::styled(" │ ", theme::dim()),
                Span::raw(chunk),
            ]));
        }
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::styled("(empty)", theme::dim())));
    }
    lines
}

/// Hard-wraps text to `width` chars, honoring newlines and expanding tabs.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for raw in text.split('\n') {
        let clean: Vec<char> = raw
            .replace('\t', "    ")
            .chars()
            .filter(|c| *c != '\r')
            .map(|c| if c.is_control() { '·' } else { c })
            .collect();
        if clean.is_empty() {
            out.push(String::new());
            continue;
        }
        out.extend(
            clean
                .chunks(width)
                .map(|chunk| chunk.iter().collect::<String>()),
        );
    }
    out
}

fn format_score(score: f64) -> String {
    if score.fract() == 0.0 && score.abs() < 1e15 {
        format!("{}", score as i64)
    } else {
        format!("{score}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_and_keeps_empty_lines() {
        assert_eq!(wrap("abcdef", 4), ["abcd", "ef"]);
        assert_eq!(wrap("a\n\nb", 4), ["a", "", "b"]);
        assert_eq!(wrap("a\tb", 10), ["a    b"]);
    }

    #[test]
    fn scores() {
        assert_eq!(format_score(3.0), "3");
        assert_eq!(format_score(2.5), "2.5");
    }

    #[test]
    fn json_keys_are_split() {
        let line = json_line("  \"name\": \"x\"".into());
        assert_eq!(line.spans.len(), 2);
        assert_eq!(line.spans[0].content, "  \"name\"");
    }
}
