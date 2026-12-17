use unicode_width::UnicodeWidthStr;

/// A small multiline text buffer with a cursor, used by the snippet form.
///
/// The cursor column counts characters (not bytes) so editing never splits a
/// multi-byte character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextBuffer {
    lines: Vec<String>,
    row: usize,
    col: usize,
}

impl TextBuffer {
    pub fn new() -> Self {
        Self {
            lines: vec![String::new()],
            row: 0,
            col: 0,
        }
    }

    /// Creates a buffer holding `text` with the cursor at its end.
    pub fn from_text(text: &str) -> Self {
        let lines: Vec<String> = text.split('\n').map(String::from).collect();
        let row = lines.len() - 1;
        let col = lines[row].chars().count();
        Self { lines, row, col }
    }

    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    pub fn is_empty(&self) -> bool {
        self.lines.len() == 1 && self.lines[0].is_empty()
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    pub fn cursor_row(&self) -> usize {
        self.row
    }

    /// Display width of the text left of the cursor on its line.
    pub fn cursor_width(&self) -> usize {
        self.lines[self.row][..self.byte_index(self.row, self.col)].width()
    }

    fn line_len(&self, row: usize) -> usize {
        self.lines[row].chars().count()
    }

    fn byte_index(&self, row: usize, col: usize) -> usize {
        let line = &self.lines[row];
        line.char_indices().nth(col).map_or(line.len(), |(i, _)| i)
    }

    pub fn insert_char(&mut self, c: char) {
        let index = self.byte_index(self.row, self.col);
        self.lines[self.row].insert(index, c);
        self.col += 1;
    }

    pub fn insert_newline(&mut self) {
        let index = self.byte_index(self.row, self.col);
        let rest = self.lines[self.row].split_off(index);
        self.row += 1;
        self.col = 0;
        self.lines.insert(self.row, rest);
    }

    pub fn backspace(&mut self) {
        if self.col > 0 {
            let index = self.byte_index(self.row, self.col - 1);
            self.lines[self.row].remove(index);
            self.col -= 1;
        } else if self.row > 0 {
            let line = self.lines.remove(self.row);
            self.row -= 1;
            self.col = self.line_len(self.row);
            self.lines[self.row].push_str(&line);
        }
    }

    pub fn delete(&mut self) {
        if self.col < self.line_len(self.row) {
            let index = self.byte_index(self.row, self.col);
            self.lines[self.row].remove(index);
        } else if self.row + 1 < self.lines.len() {
            let next = self.lines.remove(self.row + 1);
            self.lines[self.row].push_str(&next);
        }
    }

    pub fn move_left(&mut self) {
        if self.col > 0 {
            self.col -= 1;
        } else if self.row > 0 {
            self.row -= 1;
            self.col = self.line_len(self.row);
        }
    }

    pub fn move_right(&mut self) {
        if self.col < self.line_len(self.row) {
            self.col += 1;
        } else if self.row + 1 < self.lines.len() {
            self.row += 1;
            self.col = 0;
        }
    }

    pub fn move_up(&mut self) {
        if self.row > 0 {
            self.row -= 1;
            self.col = self.col.min(self.line_len(self.row));
        }
    }

    pub fn move_down(&mut self) {
        if self.row + 1 < self.lines.len() {
            self.row += 1;
            self.col = self.col.min(self.line_len(self.row));
        }
    }

    pub fn move_home(&mut self) {
        self.col = 0;
    }

    pub fn move_end(&mut self) {
        self.col = self.line_len(self.row);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> TextBuffer {
        let mut buffer = TextBuffer::new();
        for c in text.chars() {
            if c == '\n' {
                buffer.insert_newline();
            } else {
                buffer.insert_char(c);
            }
        }
        buffer
    }

    #[test]
    fn typing_builds_multiline_text() {
        assert_eq!(typed("fn a() {\n    1\n}").text(), "fn a() {\n    1\n}");
    }

    #[test]
    fn from_text_places_the_cursor_at_the_end() {
        let buffer = TextBuffer::from_text("ab\ncde");
        assert_eq!((buffer.cursor_row(), buffer.cursor_width()), (1, 3));
    }

    #[test]
    fn inserts_in_the_middle_of_a_line() {
        let mut buffer = typed("ac");
        buffer.move_left();
        buffer.insert_char('b');
        assert_eq!(buffer.text(), "abc");
    }

    #[test]
    fn enter_splits_the_line_and_backspace_joins_it() {
        let mut buffer = typed("abcd");
        buffer.move_left();
        buffer.move_left();
        buffer.insert_newline();
        assert_eq!(buffer.text(), "ab\ncd");

        buffer.backspace();
        assert_eq!(buffer.text(), "abcd");
        assert_eq!(buffer.cursor_width(), 2);
    }

    #[test]
    fn delete_removes_forward_and_joins_at_line_end() {
        let mut buffer = typed("ab\ncd");
        buffer.move_up();
        buffer.move_home();
        buffer.delete();
        assert_eq!(buffer.text(), "b\ncd");

        buffer.move_end();
        buffer.delete();
        assert_eq!(buffer.text(), "bcd");
    }

    #[test]
    fn arrows_wrap_across_lines_and_clamp_the_column() {
        let mut buffer = typed("long line\nhi");
        buffer.move_up();
        buffer.move_end();
        buffer.move_down();
        assert_eq!((buffer.cursor_row(), buffer.cursor_width()), (1, 2));

        buffer.move_right();
        assert_eq!((buffer.cursor_row(), buffer.cursor_width()), (1, 2));
        buffer.move_home();
        buffer.move_left();
        assert_eq!((buffer.cursor_row(), buffer.cursor_width()), (0, 9));
        buffer.move_right();
        assert_eq!((buffer.cursor_row(), buffer.cursor_width()), (1, 0));
    }

    #[test]
    fn handles_multibyte_and_wide_characters() {
        let mut buffer = typed("aéb");
        buffer.move_left();
        buffer.backspace();
        assert_eq!(buffer.text(), "ab");

        let wide = typed("日本");
        assert_eq!(wide.cursor_width(), 4);
    }
}
