//! A small single-line text editor used for the `/` filter, and later for
//! commit messages, clone URLs and paths.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineInput {
    text: String,
    /// Cursor position in characters (not bytes).
    cursor: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputEvent {
    /// The text or cursor changed.
    Edited,
    /// Enter was pressed.
    Submit,
    /// Esc was pressed.
    Cancel,
    /// The key isn't an editing key (e.g. arrows up/down); the caller may use it.
    Ignored,
}

impl LineInput {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    fn byte_at(&self, char_idx: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_idx)
            .map_or(self.text.len(), |(b, _)| b)
    }

    fn len(&self) -> usize {
        self.text.chars().count()
    }

    pub fn handle(&mut self, key: KeyEvent) -> InputEvent {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Enter => return InputEvent::Submit,
            KeyCode::Esc => return InputEvent::Cancel,
            KeyCode::Char('a') if ctrl => self.cursor = 0,
            KeyCode::Char('e') if ctrl => self.cursor = self.len(),
            KeyCode::Char('u') if ctrl => {
                let b = self.byte_at(self.cursor);
                self.text.drain(..b);
                self.cursor = 0;
            }
            KeyCode::Char('w') if ctrl => self.delete_word(),
            KeyCode::Char(_) if ctrl => return InputEvent::Ignored,
            KeyCode::Char(c) => {
                let b = self.byte_at(self.cursor);
                self.text.insert(b, c);
                self.cursor += 1;
            }
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                let b = self.byte_at(self.cursor);
                self.text.remove(b);
            }
            KeyCode::Delete if self.cursor < self.len() => {
                let b = self.byte_at(self.cursor);
                self.text.remove(b);
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.len()),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.len(),
            KeyCode::Backspace | KeyCode::Delete => {}
            _ => return InputEvent::Ignored,
        }
        InputEvent::Edited
    }

    /// Delete the word before the cursor (and any spaces after it), like a shell's Ctrl-w.
    fn delete_word(&mut self) {
        let chars: Vec<char> = self.text.chars().collect();
        let mut start = self.cursor;
        while start > 0 && chars[start - 1].is_whitespace() {
            start -= 1;
        }
        while start > 0 && !chars[start - 1].is_whitespace() {
            start -= 1;
        }
        let (a, b) = (self.byte_at(start), self.byte_at(self.cursor));
        self.text.drain(a..b);
        self.cursor = start;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(s: &str) -> LineInput {
        let mut i = LineInput::default();
        for c in s.chars() {
            i.handle(KeyEvent::from(KeyCode::Char(c)));
        }
        i
    }

    fn ctrl(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
    }

    #[test]
    fn typing_and_editing() {
        let mut i = typed("nvm");
        i.handle(KeyEvent::from(KeyCode::Left));
        i.handle(KeyEvent::from(KeyCode::Char('i')));
        assert_eq!(i.text(), "nvim");
        i.handle(KeyEvent::from(KeyCode::End));
        i.handle(KeyEvent::from(KeyCode::Backspace));
        assert_eq!((i.text(), i.cursor()), ("nvi", 3));
        i.handle(KeyEvent::from(KeyCode::Home));
        i.handle(KeyEvent::from(KeyCode::Delete));
        assert_eq!(i.text(), "vi");
    }

    #[test]
    fn unicode_is_edited_by_character() {
        let mut i = typed("héllo✓");
        i.handle(KeyEvent::from(KeyCode::Backspace));
        i.handle(KeyEvent::from(KeyCode::Left));
        i.handle(KeyEvent::from(KeyCode::Left));
        i.handle(KeyEvent::from(KeyCode::Left));
        i.handle(KeyEvent::from(KeyCode::Backspace));
        assert_eq!(i.text(), "hllo");
    }

    #[test]
    fn shell_style_shortcuts() {
        let mut i = typed("fix the  bug");
        i.handle(ctrl('w'));
        assert_eq!(i.text(), "fix the  ");
        i.handle(ctrl('w'));
        assert_eq!(i.text(), "fix ");
        i.handle(ctrl('a'));
        i.handle(ctrl('e'));
        i.handle(ctrl('u'));
        assert!(i.is_empty());
    }

    #[test]
    fn enter_esc_and_unknown_keys() {
        let mut i = typed("x");
        assert_eq!(i.handle(KeyEvent::from(KeyCode::Enter)), InputEvent::Submit);
        assert_eq!(i.handle(KeyEvent::from(KeyCode::Esc)), InputEvent::Cancel);
        assert_eq!(i.handle(KeyEvent::from(KeyCode::Down)), InputEvent::Ignored);
        assert_eq!(i.handle(ctrl('x')), InputEvent::Ignored);
        assert_eq!(i.text(), "x");
    }
}
