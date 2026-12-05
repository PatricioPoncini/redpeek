//! Colors and styles shared by every widget.

use ratatui::style::{Color, Modifier, Style};

use crate::db::KeyType;

pub const ACCENT: Color = Color::Red;
const BORDER: Color = Color::DarkGray;
const SELECTED_BG: Color = Color::Indexed(237);

pub fn dim() -> Style {
    Style::new().fg(Color::DarkGray)
}

pub fn bold() -> Style {
    Style::new().add_modifier(Modifier::BOLD)
}

pub fn accent() -> Style {
    Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)
}

pub fn error() -> Style {
    Style::new().fg(Color::LightRed)
}

pub fn border(focused: bool) -> Style {
    Style::new().fg(if focused { ACCENT } else { BORDER })
}

pub fn selected(focused: bool) -> Style {
    let style = Style::new().bg(SELECTED_BG);
    if focused {
        style.add_modifier(Modifier::BOLD)
    } else {
        style
    }
}

pub fn type_color(ktype: KeyType) -> Color {
    match ktype {
        KeyType::String => Color::Green,
        KeyType::Hash => Color::Magenta,
        KeyType::List => Color::Blue,
        KeyType::Set => Color::Cyan,
        KeyType::ZSet => Color::Yellow,
        KeyType::Stream => Color::LightRed,
        KeyType::Json => Color::LightGreen,
        KeyType::None | KeyType::Other => Color::Gray,
    }
}

pub fn type_badge(ktype: KeyType) -> Style {
    Style::new()
        .fg(type_color(ktype))
        .add_modifier(Modifier::BOLD)
}

pub fn spinner(tick: u64) -> &'static str {
    const FRAMES: [&str; 8] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧"];
    FRAMES[(tick % FRAMES.len() as u64) as usize]
}
