//! A minimal single-line text input with a cursor.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Input {
    value: String,
    /// Cursor position in chars (not bytes).
    cursor: usize,
}

impl Input {
    pub fn new(value: impl Into<String>) -> Self {
        let value = value.into();
        let cursor = value.chars().count();
        Self { value, cursor }
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn is_empty(&self) -> bool {
        self.value.is_empty()
    }

    pub fn set(&mut self, value: impl Into<String>) {
        *self = Self::new(value);
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Returns the value and clears the input.
    pub fn take(&mut self) -> String {
        std::mem::take(self).value
    }

    pub fn insert(&mut self, ch: char) {
        let idx = self.byte_index();
        self.value.insert(idx, ch);
        self.cursor += 1;
    }

    pub fn backspace(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        self.cursor -= 1;
        let idx = self.byte_index();
        self.value.remove(idx);
        true
    }

    pub fn delete(&mut self) -> bool {
        if self.cursor >= self.value.chars().count() {
            return false;
        }
        let idx = self.byte_index();
        self.value.remove(idx);
        true
    }

    /// Deletes the word before the cursor (ctrl-w).
    pub fn delete_word(&mut self) -> bool {
        let before: Vec<char> = self.value.chars().take(self.cursor).collect();
        let mut start = before.len();
        while start > 0 && before[start - 1].is_whitespace() {
            start -= 1;
        }
        while start > 0 && !before[start - 1].is_whitespace() {
            start -= 1;
        }
        if start == self.cursor {
            return false;
        }
        let rest: String = self.value.chars().skip(self.cursor).collect();
        self.value = before[..start].iter().collect::<String>() + &rest;
        self.cursor = start;
        true
    }

    pub fn left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn right(&mut self) {
        self.cursor = (self.cursor + 1).min(self.value.chars().count());
    }

    pub fn home(&mut self) {
        self.cursor = 0;
    }

    pub fn end(&mut self) {
        self.cursor = self.value.chars().count();
    }

    /// Applies common editing keys. Returns `true` if the text changed.
    pub fn handle_key(&mut self, key: KeyEvent) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('a') if ctrl => {
                self.home();
                false
            }
            KeyCode::Char('e') if ctrl => {
                self.end();
                false
            }
            KeyCode::Char('u') if ctrl => {
                let changed = !self.value.is_empty();
                self.clear();
                changed
            }
            KeyCode::Char('w') if ctrl => self.delete_word(),
            KeyCode::Char(ch) if !ctrl => {
                self.insert(ch);
                true
            }
            KeyCode::Backspace => self.backspace(),
            KeyCode::Delete => self.delete(),
            KeyCode::Left => {
                self.left();
                false
            }
            KeyCode::Right => {
                self.right();
                false
            }
            KeyCode::Home => {
                self.home();
                false
            }
            KeyCode::End => {
                self.end();
                false
            }
            _ => false,
        }
    }

    /// The slice of text that fits in `width` columns, plus the cursor column.
    pub fn visible(&self, width: usize) -> (String, usize) {
        let width = width.max(1);
        let start = self.cursor.saturating_sub(width - 1);
        let text: String = self.value.chars().skip(start).take(width).collect();
        (text, self.cursor - start)
    }

    fn byte_index(&self) -> usize {
        self.value
            .char_indices()
            .nth(self.cursor)
            .map_or(self.value.len(), |(i, _)| i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_with_unicode() {
        let mut input = Input::new("añb");
        input.left();
        input.backspace();
        assert_eq!(input.value(), "ab");
        input.insert('ü');
        assert_eq!(input.value(), "aüb");
        input.home();
        assert!(input.delete());
        assert_eq!(input.value(), "üb");
    }

    #[test]
    fn delete_word() {
        let mut input = Input::new("GET user:1 ");
        assert!(input.delete_word());
        assert_eq!(input.value(), "GET ");
    }

    #[test]
    fn visible_window_follows_cursor() {
        let input = Input::new("0123456789");
        assert_eq!(input.visible(4), ("789".to_string(), 3));
        let mut input = input;
        input.home();
        assert_eq!(input.visible(4), ("0123".to_string(), 0));
    }

    #[test]
    fn take_clears() {
        let mut input = Input::new("x");
        assert_eq!(input.take(), "x");
        assert!(input.is_empty());
        assert_eq!(input.cursor(), 0);
    }
}
