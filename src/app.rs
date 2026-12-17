use std::{borrow::Cow, io};

use ratatui::{
    DefaultTerminal, Frame,
    crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    layout::{Alignment, Constraint, Layout, Position, Rect},
    text::Line,
    widgets::{Block, BorderType, Clear, List, ListItem, ListState, Paragraph},
};

use crate::clipboard::{Clipboard, SystemClipboard};
use crate::db::{Snippet, Store};
use crate::editor::TextBuffer;
use crate::theme;

const TAB_WIDTH: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Title,
    Body,
}

struct Form {
    /// Id of the snippet being edited, or `None` when creating a new one.
    editing: Option<i64>,
    title: TextBuffer,
    body: TextBuffer,
    focus: Field,
}

enum FormAction {
    None,
    Save,
    Cancel,
}

impl Form {
    fn new() -> Self {
        Self {
            editing: None,
            title: TextBuffer::new(),
            body: TextBuffer::new(),
            focus: Field::Title,
        }
    }

    fn edit(snippet: &Snippet) -> Self {
        Self {
            editing: Some(snippet.id),
            title: TextBuffer::from_text(&snippet.title),
            body: TextBuffer::from_text(&snippet.body),
            focus: Field::Body,
        }
    }

    fn focused(&mut self) -> &mut TextBuffer {
        match self.focus {
            Field::Title => &mut self.title,
            Field::Body => &mut self.body,
        }
    }

    fn handle_key(&mut self, key: KeyEvent) -> FormAction {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Esc => return FormAction::Cancel,
            KeyCode::Char('s') if ctrl => return FormAction::Save,
            KeyCode::BackTab => self.focus = Field::Title,
            KeyCode::Tab | KeyCode::Enter | KeyCode::Down if self.focus == Field::Title => {
                self.focus = Field::Body;
            }
            KeyCode::Up if self.focus == Field::Body && self.body.cursor_row() == 0 => {
                self.focus = Field::Title;
            }
            KeyCode::Tab => {
                for _ in 0..TAB_WIDTH {
                    self.body.insert_char(' ');
                }
            }
            KeyCode::Enter => self.body.insert_newline(),
            KeyCode::Up => self.focused().move_up(),
            KeyCode::Down => self.focused().move_down(),
            _ => {
                apply_edit_key(self.focused(), key);
            }
        }
        FormAction::None
    }
}

/// Applies a single-line editing key (typing, deleting, horizontal movement)
/// to `buffer`. Returns whether the key was an editing key.
fn apply_edit_key(buffer: &mut TextBuffer, key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Backspace => buffer.backspace(),
        KeyCode::Delete => buffer.delete(),
        KeyCode::Left => buffer.move_left(),
        KeyCode::Right => buffer.move_right(),
        KeyCode::Home => buffer.move_home(),
        KeyCode::End => buffer.move_end(),
        // AltGr is reported as Ctrl+Alt on Windows, so it must still type.
        KeyCode::Char(c)
            if !key.modifiers.contains(KeyModifiers::CONTROL)
                || key.modifiers.contains(KeyModifiers::ALT) =>
        {
            buffer.insert_char(c);
        }
        _ => return false,
    }
    true
}

enum Mode {
    Browse,
    Search,
    Form(Form),
    ConfirmDelete(i64),
}

pub struct App {
    store: Store,
    clipboard: Box<dyn Clipboard>,
    /// Snippets matching `query`, in display order.
    snippets: Vec<Snippet>,
    query: TextBuffer,
    list_state: ListState,
    mode: Mode,
    /// Error shown in the footer until the next key press.
    status: Option<String>,
    /// Confirmation shown in the footer until the next key press.
    notice: Option<String>,
    should_quit: bool,
}

impl App {
    pub fn new(store: Store) -> Self {
        Self::with_clipboard(store, Box::new(SystemClipboard::default()))
    }

    fn with_clipboard(store: Store, clipboard: Box<dyn Clipboard>) -> Self {
        let mut app = Self {
            store,
            clipboard,
            snippets: Vec::new(),
            query: TextBuffer::new(),
            list_state: ListState::default(),
            mode: Mode::Browse,
            status: None,
            notice: None,
            should_quit: false,
        };
        app.reload(None);
        app
    }

    pub fn run(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        let mut needs_redraw = true;
        while !self.should_quit {
            if needs_redraw {
                terminal.draw(|frame| self.draw(frame))?;
            }
            // Windows also reports key releases, which never change the screen.
            needs_redraw = match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    self.handle_key(key);
                    true
                }
                Event::Resize(..) => true,
                _ => false,
            };
        }
        Ok(())
    }

    /// Reloads snippets matching the current query, selecting `select_id` if
    /// given and otherwise keeping the current position. If loading fails the
    /// list on screen is kept and the error is reported.
    fn reload(&mut self, select_id: Option<i64>) {
        let all = match self.store.list() {
            Ok(snippets) => snippets,
            Err(e) => {
                self.status = Some(format!("Could not load snippets: {e}"));
                return;
            }
        };
        let query = self.query.text().to_lowercase();
        self.snippets = all
            .into_iter()
            .filter(|snippet| matches_query(snippet, &query))
            .collect();
        let selected = select_id
            .and_then(|id| self.snippets.iter().position(|s| s.id == id))
            .or(self.list_state.selected())
            .map(|i| i.min(self.snippets.len().saturating_sub(1)))
            .filter(|_| !self.snippets.is_empty());
        self.list_state.select(selected);
    }

    /// Re-applies the query and selects the first match.
    fn apply_query(&mut self) {
        self.reload(None);
        self.list_state.select(if self.snippets.is_empty() {
            None
        } else {
            Some(0)
        });
    }

    fn clear_query(&mut self) {
        self.query = TextBuffer::new();
        self.apply_query();
    }

    /// Reloads and selects `id`, dropping the query if it hides that snippet.
    fn show_snippet(&mut self, id: i64) {
        self.reload(Some(id));
        if !self.query.is_empty() && !self.snippets.iter().any(|s| s.id == id) {
            self.query = TextBuffer::new();
            self.reload(Some(id));
        }
    }

    fn move_selection(&mut self, delta: isize) {
        if self.snippets.is_empty() {
            return;
        }
        let last = self.snippets.len() as isize - 1;
        let current = self.list_state.selected().unwrap_or(0) as isize;
        self.list_state
            .select(Some((current + delta).clamp(0, last) as usize));
    }

    fn handle_key(&mut self, key: KeyEvent) {
        // Windows reports both press and release events.
        if key.kind != KeyEventKind::Press {
            return;
        }
        if key.code == KeyCode::Char('c') && key.modifiers == KeyModifiers::CONTROL {
            self.should_quit = true;
            return;
        }
        // A message stays visible until the next key press.
        self.status = None;
        self.notice = None;
        let action = match &mut self.mode {
            Mode::Form(form) => form.handle_key(key),
            Mode::ConfirmDelete(id) => {
                let id = *id;
                self.handle_confirm_delete_key(id, key);
                return;
            }
            Mode::Search => {
                self.handle_search_key(key);
                return;
            }
            Mode::Browse => {
                self.handle_browse_key(key);
                return;
            }
        };
        match action {
            FormAction::None => {}
            FormAction::Cancel => self.mode = Mode::Browse,
            FormAction::Save => self.save_snippet(),
        }
    }

    fn selected_snippet(&self) -> Option<&Snippet> {
        self.list_state
            .selected()
            .and_then(|i| self.snippets.get(i))
    }

    fn handle_browse_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Esc if self.query.is_empty() => self.should_quit = true,
            KeyCode::Esc => self.clear_query(),
            KeyCode::Char('/' | 's') => self.mode = Mode::Search,
            KeyCode::Char('n') => self.mode = Mode::Form(Form::new()),
            KeyCode::Char('e') | KeyCode::Enter => {
                if let Some(snippet) = self.selected_snippet() {
                    self.mode = Mode::Form(Form::edit(snippet));
                }
            }
            KeyCode::Char('c' | 'y') => self.copy_selected_body(),
            KeyCode::Char('d') | KeyCode::Delete => {
                if let Some(snippet) = self.selected_snippet() {
                    self.mode = Mode::ConfirmDelete(snippet.id);
                }
            }
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            _ => {}
        }
    }

    fn copy_selected_body(&mut self) {
        let Some(snippet) = self
            .list_state
            .selected()
            .and_then(|i| self.snippets.get(i))
        else {
            return;
        };
        match self.clipboard.set_text(&snippet.body) {
            Ok(()) => self.notice = Some(format!("Copied \"{}\" to the clipboard", snippet.title)),
            Err(e) => self.status = Some(format!("Could not copy to the clipboard: {e}")),
        }
    }

    fn handle_search_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.mode = Mode::Browse;
                self.clear_query();
            }
            KeyCode::Enter => self.mode = Mode::Browse,
            KeyCode::Down => self.move_selection(1),
            KeyCode::Up => self.move_selection(-1),
            _ => {
                let before = self.query.text();
                apply_edit_key(&mut self.query, key);
                if self.query.text() != before {
                    self.apply_query();
                }
            }
        }
    }

    fn handle_confirm_delete_key(&mut self, id: i64, key: KeyEvent) {
        match key.code {
            KeyCode::Char('y') => {
                self.mode = Mode::Browse;
                match self.store.delete(id) {
                    Ok(()) => self.reload(None),
                    Err(e) => self.status = Some(format!("Could not delete snippet: {e}")),
                }
            }
            KeyCode::Char('n') | KeyCode::Esc => self.mode = Mode::Browse,
            _ => {}
        }
    }

    fn save_snippet(&mut self) {
        let Mode::Form(form) = &self.mode else {
            return;
        };
        let title = form.title.text();
        let title = title.trim();
        if title.is_empty() {
            self.status = Some("Title cannot be empty".into());
            return;
        }
        let body = form.body.text();
        let saved = match form.editing {
            Some(id) => self.store.update(id, title, &body).map(|()| id),
            None => self.store.insert(title, &body),
        };
        // On failure the form stays open so nothing typed is lost.
        match saved {
            Ok(id) => {
                self.mode = Mode::Browse;
                self.show_snippet(id);
            }
            Err(e) => self.status = Some(format!("Could not save snippet: {e}")),
        }
    }

    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        frame.render_widget(Block::new().style(theme::base()), area);

        let [main, footer] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);

        let hint = match &self.mode {
            Mode::Browse if self.query.is_empty() => {
                "n: new  e: edit  c: copy  d: delete  s or /: search  q/Esc: quit"
            }
            Mode::Browse => {
                "n: new  e: edit  c: copy  d: delete  s or /: search  Esc: clear  q: quit"
            }
            Mode::Search => "Enter: keep results  Esc: clear search  ↑/↓: move",
            Mode::Form(_) => "Ctrl+S: save  Esc: cancel  Tab: next field  Shift+Tab: title",
            Mode::ConfirmDelete(_) => "y: delete  n/Esc: cancel",
        };
        let footer_text = match (&self.status, &self.notice) {
            (Some(message), _) => Paragraph::new(message.as_str()).style(theme::error()),
            (None, Some(message)) => Paragraph::new(message.as_str()).style(theme::success()),
            (None, None) => Paragraph::new(hint).style(theme::hint()),
        };
        frame.render_widget(footer_text, footer);

        if let Mode::Form(form) = &self.mode {
            render_form(frame, main, form);
            return;
        }
        self.render_browser(frame, main);
        if let Mode::ConfirmDelete(id) = self.mode
            && let Some(snippet) = self.snippets.iter().find(|s| s.id == id)
        {
            render_confirm_delete(frame, main, &snippet.title);
        }
    }

    fn render_browser(&mut self, frame: &mut Frame, area: Rect) {
        let searching = matches!(self.mode, Mode::Search);
        let area = if searching || !self.query.is_empty() {
            let [search_area, rest] =
                Layout::vertical([Constraint::Length(3), Constraint::Min(0)]).areas(area);
            render_field(frame, search_area, "Search", &self.query, searching);
            rest
        } else {
            area
        };
        let [list_area, preview_area] =
            Layout::horizontal([Constraint::Percentage(35), Constraint::Percentage(65)])
                .areas(area);

        let items: Vec<ListItem> = self
            .snippets
            .iter()
            .map(|s| ListItem::new(s.title.as_str()))
            .collect();
        let list_title = if self.query.is_empty() {
            "ssnap".to_string()
        } else {
            format!("ssnap ({} found)", self.snippets.len())
        };
        let list = List::new(items)
            .block(panel(&list_title, true))
            .highlight_style(theme::selected())
            .highlight_symbol("▶ ");
        frame.render_stateful_widget(list, list_area, &mut self.list_state);

        let preview = match self
            .list_state
            .selected()
            .and_then(|i| self.snippets.get(i))
        {
            Some(snippet) => Cow::Borrowed(snippet.body.as_str()),
            None if self.query.is_empty() => {
                Cow::Borrowed("No snippets yet. Press n to create one.")
            }
            None => Cow::Owned(format!("No snippets match \"{}\".", self.query.text())),
        };
        frame.render_widget(
            Paragraph::new(preview)
                .style(theme::base())
                .block(panel("Preview", false)),
            preview_area,
        );
    }
}

/// Whether the snippet's title or body contains `query`, ignoring case.
/// `query` must already be lowercase.
fn matches_query(snippet: &Snippet, query: &str) -> bool {
    query.is_empty()
        || snippet.title.to_lowercase().contains(query)
        || snippet.body.to_lowercase().contains(query)
}

fn panel(title: &str, focused: bool) -> Block<'_> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(if focused {
            theme::focused_border()
        } else {
            theme::border()
        })
        .title(Line::styled(format!(" {title} "), theme::title()))
        .style(theme::base())
}

fn render_form(frame: &mut Frame, area: Rect, form: &Form) {
    let [title_area, body_area] =
        Layout::vertical([Constraint::Length(3), Constraint::Min(3)]).areas(area);

    render_field(
        frame,
        title_area,
        "Title",
        &form.title,
        form.focus == Field::Title,
    );
    render_field(
        frame,
        body_area,
        "Body",
        &form.body,
        form.focus == Field::Body,
    );
}

/// Renders an editable field, scrolling so the cursor stays visible, and
/// places the terminal cursor there when the field has focus.
fn render_field(frame: &mut Frame, area: Rect, title: &str, buffer: &TextBuffer, focused: bool) {
    let inner_height = area.height.saturating_sub(2) as usize;
    let inner_width = area.width.saturating_sub(2) as usize;
    let scroll_y = buffer
        .cursor_row()
        .saturating_sub(inner_height.saturating_sub(1));
    let scroll_x = buffer
        .cursor_width()
        .saturating_sub(inner_width.saturating_sub(1));

    let lines: Vec<Line> = buffer
        .lines()
        .iter()
        .map(|line| Line::raw(line.as_str()))
        .collect();
    frame.render_widget(
        Paragraph::new(lines)
            .style(theme::base())
            .scroll((scroll_y as u16, scroll_x as u16))
            .block(panel(title, focused)),
        area,
    );

    if focused {
        let x = area.x + 1 + (buffer.cursor_width() - scroll_x) as u16;
        let y = area.y + 1 + (buffer.cursor_row() - scroll_y) as u16;
        frame.set_cursor_position(Position::new(x, y));
    }
}

fn render_confirm_delete(frame: &mut Frame, area: Rect, title: &str) {
    let dialog = centered(area, 50, 5);
    frame.render_widget(Clear, dialog);
    frame.render_widget(
        Paragraph::new(vec![
            Line::raw(format!("Delete \"{title}\"?")),
            Line::styled("y: delete   n/Esc: cancel", theme::hint()),
        ])
        .alignment(Alignment::Center)
        .style(theme::base())
        .block(panel("Delete snippet", true)),
        dialog,
    );
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let [_, row, _] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(height.min(area.height)),
        Constraint::Fill(1),
    ])
    .areas(area);
    let [_, cell, _] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(width.min(area.width)),
        Constraint::Fill(1),
    ])
    .areas(row);
    cell
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use super::*;

    fn app() -> App {
        App::new(Store::open_in_memory().unwrap())
    }

    fn press(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
        app.handle_key(KeyEvent::new(code, modifiers));
    }

    fn tap(app: &mut App, code: KeyCode) {
        press(app, code, KeyModifiers::NONE);
    }

    fn type_text(app: &mut App, text: &str) {
        for c in text.chars() {
            tap(app, KeyCode::Char(c));
        }
    }

    fn save(app: &mut App) {
        press(app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    }

    fn create_snippet(app: &mut App, title: &str, body_lines: &[&str]) {
        tap(app, KeyCode::Char('n'));
        type_text(app, title);
        tap(app, KeyCode::Tab);
        for (i, line) in body_lines.iter().enumerate() {
            if i > 0 {
                tap(app, KeyCode::Enter);
            }
            type_text(app, line);
        }
        save(app);
    }

    fn screen(app: &mut App, width: u16, height: u16) -> ratatui::buffer::Buffer {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        terminal.backend().buffer().clone()
    }

    fn text_of(buffer: &ratatui::buffer::Buffer) -> String {
        buffer.content().iter().map(|c| c.symbol()).collect()
    }

    #[test]
    fn quits_on_q_esc_and_ctrl_c() {
        for (code, modifiers) in [
            (KeyCode::Char('q'), KeyModifiers::NONE),
            (KeyCode::Esc, KeyModifiers::NONE),
            (KeyCode::Char('c'), KeyModifiers::CONTROL),
        ] {
            let mut app = app();
            press(&mut app, code, modifiers);
            assert!(app.should_quit, "{code:?} should quit");
        }
    }

    #[test]
    fn ignores_other_keys_and_key_releases() {
        let mut app = app();
        tap(&mut app, KeyCode::Char('x'));
        let mut release = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE);
        release.kind = KeyEventKind::Release;
        app.handle_key(release);
        assert!(!app.should_quit);
    }

    #[test]
    fn creates_a_multiline_snippet_and_selects_it() {
        let mut app = app();
        create_snippet(&mut app, "Hello", &["fn main() {", "}"]);

        assert!(matches!(app.mode, Mode::Browse));
        assert_eq!(app.snippets.len(), 1);
        assert_eq!(app.snippets[0].title, "Hello");
        assert_eq!(app.snippets[0].body, "fn main() {\n}");
        assert_eq!(app.list_state.selected(), Some(0));
    }

    #[test]
    fn rejects_an_empty_title() {
        let mut app = app();
        tap(&mut app, KeyCode::Char('n'));
        save(&mut app);

        assert!(matches!(app.mode, Mode::Form(_)));
        assert_eq!(app.status.as_deref(), Some("Title cannot be empty"));
        assert!(app.snippets.is_empty());
    }

    #[test]
    fn escape_cancels_without_saving() {
        let mut app = app();
        tap(&mut app, KeyCode::Char('n'));
        type_text(&mut app, "draft");
        tap(&mut app, KeyCode::Esc);

        assert!(matches!(app.mode, Mode::Browse));
        assert!(!app.should_quit);
        assert!(app.snippets.is_empty());
    }

    #[test]
    fn edits_text_at_the_cursor_position() {
        let mut app = app();
        create_snippet(&mut app, "alpha", &["one", "two"]);

        tap(&mut app, KeyCode::Char('e'));
        tap(&mut app, KeyCode::Up);
        type_text(&mut app, "!");
        tap(&mut app, KeyCode::Home);
        type_text(&mut app, ">");
        save(&mut app);

        assert!(matches!(app.mode, Mode::Browse));
        assert_eq!(app.snippets.len(), 1);
        assert_eq!(app.snippets[0].title, "alpha");
        assert_eq!(app.snippets[0].body, ">one!\ntwo");
    }

    #[test]
    fn renaming_keeps_the_snippet_selected() {
        let mut app = app();
        create_snippet(&mut app, "b", &["2"]);
        create_snippet(&mut app, "a", &["1"]);
        assert_eq!(app.list_state.selected(), Some(0));

        tap(&mut app, KeyCode::Char('e'));
        tap(&mut app, KeyCode::BackTab);
        tap(&mut app, KeyCode::Backspace);
        type_text(&mut app, "z");
        save(&mut app);

        assert_eq!(app.snippets[1].title, "z");
        assert_eq!(app.list_state.selected(), Some(1));
    }

    #[test]
    fn cancelling_an_edit_leaves_the_snippet_unchanged() {
        let mut app = app();
        create_snippet(&mut app, "keep", &["body"]);

        tap(&mut app, KeyCode::Char('e'));
        type_text(&mut app, "junk");
        tap(&mut app, KeyCode::Esc);

        assert!(matches!(app.mode, Mode::Browse));
        assert_eq!(app.snippets[0].body, "body");
        assert_eq!(app.store.list().unwrap()[0].body, "body");
    }

    #[test]
    fn arrow_keys_move_between_the_title_and_body() {
        let mut app = app();
        tap(&mut app, KeyCode::Char('n'));
        type_text(&mut app, "t");
        tap(&mut app, KeyCode::Down);
        assert!(matches!(&app.mode, Mode::Form(f) if f.focus == Field::Body));
        tap(&mut app, KeyCode::Up);
        type_text(&mut app, "x");

        let Mode::Form(form) = &app.mode else {
            panic!("expected the form to stay open");
        };
        assert_eq!(form.focus, Field::Title);
        assert_eq!(form.title.text(), "tx");
    }

    #[test]
    fn delete_requires_confirmation() {
        let mut app = app();
        create_snippet(&mut app, "a", &["1"]);
        create_snippet(&mut app, "b", &["2"]);

        tap(&mut app, KeyCode::Char('d'));
        assert!(matches!(app.mode, Mode::ConfirmDelete(_)));
        tap(&mut app, KeyCode::Enter);
        assert!(matches!(app.mode, Mode::ConfirmDelete(_)));
        tap(&mut app, KeyCode::Char('n'));
        assert!(matches!(app.mode, Mode::Browse));
        assert_eq!(app.snippets.len(), 2);

        tap(&mut app, KeyCode::Char('d'));
        tap(&mut app, KeyCode::Char('y'));
        assert!(matches!(app.mode, Mode::Browse));
        assert_eq!(app.snippets.len(), 1);
        assert_eq!(app.snippets[0].title, "a");
        assert_eq!(app.list_state.selected(), Some(0));
        assert_eq!(app.store.list().unwrap().len(), 1);
    }

    #[test]
    fn deleting_the_last_snippet_clears_the_selection() {
        let mut app = app();
        create_snippet(&mut app, "only", &["x"]);

        tap(&mut app, KeyCode::Char('d'));
        tap(&mut app, KeyCode::Char('y'));

        assert!(app.snippets.is_empty());
        assert_eq!(app.list_state.selected(), None);
    }

    #[test]
    fn edit_and_delete_do_nothing_without_a_selection() {
        let mut app = app();
        tap(&mut app, KeyCode::Char('e'));
        tap(&mut app, KeyCode::Char('d'));
        assert!(matches!(app.mode, Mode::Browse));
    }

    #[test]
    fn delete_dialog_names_the_snippet() {
        let mut app = app();
        create_snippet(&mut app, "greeting", &["hi"]);
        tap(&mut app, KeyCode::Char('d'));

        assert!(text_of(&screen(&mut app, 80, 12)).contains("Delete \"greeting\"?"));
    }

    #[test]
    fn editing_a_long_snippet_keeps_the_cursor_inside_the_field() {
        let mut app = app();
        create_snippet(&mut app, "long", &["first"]);
        tap(&mut app, KeyCode::Char('e'));
        for i in 0..30 {
            tap(&mut app, KeyCode::Enter);
            type_text(&mut app, &format!("line {i} {}", "x".repeat(60)));
        }

        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(40, 12)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        // 40 columns leave 38 inside the border, so the cursor sits on the last
        // one. The body box spans rows 3..11, so the cursor is on its last row.
        terminal
            .backend_mut()
            .assert_cursor_position(Position::new(38, 9));
    }

    fn sample_app() -> App {
        let mut app = app();
        create_snippet(&mut app, "Alpha", &["Foo"]);
        create_snippet(&mut app, "beta", &["BAR"]);
        create_snippet(&mut app, "gamma", &["baz"]);
        app
    }

    #[derive(Default)]
    struct FakeClipboard {
        copied: Rc<RefCell<Vec<String>>>,
        error: Option<String>,
    }

    impl Clipboard for FakeClipboard {
        fn set_text(&mut self, text: &str) -> Result<(), String> {
            if let Some(error) = &self.error {
                return Err(error.clone());
            }
            self.copied.borrow_mut().push(text.to_string());
            Ok(())
        }
    }

    fn app_with_fake_clipboard() -> (App, Rc<RefCell<Vec<String>>>) {
        let clipboard = FakeClipboard::default();
        let copied = Rc::clone(&clipboard.copied);
        let app = App::with_clipboard(Store::open_in_memory().unwrap(), Box::new(clipboard));
        (app, copied)
    }

    #[test]
    fn c_copies_the_selected_body_exactly_and_confirms() {
        let (mut app, copied) = app_with_fake_clipboard();
        create_snippet(&mut app, "greeting", &["fn hi() {", "    1", "}"]);

        tap(&mut app, KeyCode::Char('c'));

        assert_eq!(*copied.borrow(), ["fn hi() {\n    1\n}"]);
        assert!(text_of(&screen(&mut app, 80, 8)).contains("Copied \"greeting\""));
        tap(&mut app, KeyCode::Down);
        assert_eq!(app.notice, None);
    }

    #[test]
    fn y_copies_the_snippet_that_is_currently_selected() {
        let (mut app, copied) = app_with_fake_clipboard();
        create_snippet(&mut app, "a", &["first"]);
        create_snippet(&mut app, "b", &["second"]);

        tap(&mut app, KeyCode::Char('k'));
        tap(&mut app, KeyCode::Char('y'));

        assert_eq!(*copied.borrow(), ["first"]);
    }

    #[test]
    fn copy_does_nothing_without_a_selection() {
        let (mut app, copied) = app_with_fake_clipboard();
        tap(&mut app, KeyCode::Char('c'));

        assert!(copied.borrow().is_empty());
        assert_eq!(app.notice, None);
        assert_eq!(app.status, None);
    }

    #[test]
    fn typing_c_in_search_or_the_form_does_not_copy() {
        let (mut app, copied) = app_with_fake_clipboard();
        create_snippet(&mut app, "code", &["body"]);

        search(&mut app, "c");
        assert_eq!(app.query.text(), "c");
        tap(&mut app, KeyCode::Enter);
        tap(&mut app, KeyCode::Char('e'));
        type_text(&mut app, "c");

        assert!(copied.borrow().is_empty());
    }

    #[test]
    fn clipboard_failures_are_reported() {
        let clipboard = FakeClipboard {
            error: Some("no clipboard available".into()),
            ..FakeClipboard::default()
        };
        let mut app = App::with_clipboard(Store::open_in_memory().unwrap(), Box::new(clipboard));
        create_snippet(&mut app, "x", &["y"]);

        tap(&mut app, KeyCode::Char('c'));

        assert_eq!(
            app.status.as_deref(),
            Some("Could not copy to the clipboard: no clipboard available")
        );
        assert_eq!(app.notice, None);
    }

    fn search(app: &mut App, query: &str) {
        tap(app, KeyCode::Char('/'));
        type_text(app, query);
    }

    fn titles(app: &App) -> Vec<&str> {
        app.snippets.iter().map(|s| s.title.as_str()).collect()
    }

    #[test]
    fn search_matches_titles_and_bodies_ignoring_case() {
        let mut app = sample_app();

        search(&mut app, "ALPHA");
        assert_eq!(titles(&app), ["Alpha"]);
        tap(&mut app, KeyCode::Esc);
        assert_eq!(titles(&app), ["Alpha", "beta", "gamma"]);

        search(&mut app, "bar");
        assert_eq!(titles(&app), ["beta"]);
        tap(&mut app, KeyCode::Esc);

        search(&mut app, "ba");
        assert_eq!(titles(&app), ["beta", "gamma"]);
    }

    #[test]
    fn search_is_case_insensitive_for_non_ascii_text() {
        let mut app = app();
        create_snippet(&mut app, "Ärger", &["x"]);
        create_snippet(&mut app, "other", &["y"]);

        search(&mut app, "ärger");
        assert_eq!(titles(&app), ["Ärger"]);
        tap(&mut app, KeyCode::Esc);
        search(&mut app, "ÄRGER");
        assert_eq!(titles(&app), ["Ärger"]);
    }

    #[test]
    fn search_opens_with_slash_even_with_shift_held_and_with_s() {
        // Nordic layouts type `/` as Shift+7, so Shift may accompany the key.
        let mut app = app();
        press(&mut app, KeyCode::Char('/'), KeyModifiers::SHIFT);
        assert!(matches!(app.mode, Mode::Search));

        tap(&mut app, KeyCode::Esc);
        tap(&mut app, KeyCode::Char('s'));
        assert!(matches!(app.mode, Mode::Search));
    }

    #[test]
    fn search_results_update_as_you_type_and_select_the_first_match() {
        let mut app = sample_app();

        search(&mut app, "a");
        assert_eq!(titles(&app), ["Alpha", "beta", "gamma"]);
        tap(&mut app, KeyCode::Down);
        assert_eq!(app.list_state.selected(), Some(1));

        type_text(&mut app, "m");
        assert_eq!(titles(&app), ["gamma"]);
        assert_eq!(app.list_state.selected(), Some(0));

        tap(&mut app, KeyCode::Backspace);
        assert_eq!(titles(&app), ["Alpha", "beta", "gamma"]);
    }

    #[test]
    fn enter_keeps_the_filter_and_escape_clears_it_before_quitting() {
        let mut app = sample_app();
        search(&mut app, "bar");

        tap(&mut app, KeyCode::Enter);
        assert!(matches!(app.mode, Mode::Browse));
        assert_eq!(titles(&app), ["beta"]);

        tap(&mut app, KeyCode::Esc);
        assert!(app.query.is_empty());
        assert_eq!(app.snippets.len(), 3);
        assert!(!app.should_quit);

        tap(&mut app, KeyCode::Esc);
        assert!(app.should_quit);
    }

    #[test]
    fn no_matches_shows_a_message_and_disables_edit_and_delete() {
        let mut app = sample_app();
        search(&mut app, "zzz");
        tap(&mut app, KeyCode::Enter);

        assert!(app.snippets.is_empty());
        assert_eq!(app.list_state.selected(), None);
        assert!(text_of(&screen(&mut app, 80, 12)).contains("No snippets match \"zzz\""));

        tap(&mut app, KeyCode::Char('e'));
        tap(&mut app, KeyCode::Char('d'));
        assert!(matches!(app.mode, Mode::Browse));
    }

    #[test]
    fn saving_a_snippet_hidden_by_the_filter_clears_it() {
        let mut app = sample_app();
        search(&mut app, "bar");
        tap(&mut app, KeyCode::Enter);

        create_snippet(&mut app, "delta", &["x"]);

        assert!(app.query.is_empty());
        assert_eq!(app.snippets.len(), 4);
        assert_eq!(app.selected_snippet().unwrap().title, "delta");
    }

    #[test]
    fn editing_a_snippet_that_still_matches_keeps_the_filter() {
        let mut app = sample_app();
        search(&mut app, "bar");
        tap(&mut app, KeyCode::Enter);

        tap(&mut app, KeyCode::Char('e'));
        type_text(&mut app, "!");
        save(&mut app);

        assert_eq!(app.query.text(), "bar");
        assert_eq!(titles(&app), ["beta"]);
    }

    #[test]
    fn search_box_shows_the_query_and_result_count() {
        let mut app = sample_app();
        search(&mut app, "bar");

        let text = text_of(&screen(&mut app, 80, 12));
        assert!(text.contains("Search"));
        assert!(text.contains("1 found"));
    }

    #[test]
    fn database_errors_are_reported_without_losing_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("snippets.db");
        let mut app = App::new(Store::open(&path).unwrap());
        create_snippet(&mut app, "keep", &["body"]);

        // Break the database behind the app's back.
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch("DROP TABLE snippets")
            .unwrap();

        // A failed save reports the error and keeps the typed text.
        tap(&mut app, KeyCode::Char('e'));
        type_text(&mut app, "!");
        save(&mut app);
        assert!(
            app.status
                .as_deref()
                .is_some_and(|s| s.starts_with("Could not save snippet"))
        );
        let Mode::Form(form) = &app.mode else {
            panic!("the form should stay open after a failed save");
        };
        assert_eq!(form.body.text(), "body!");
        tap(&mut app, KeyCode::Esc);
        assert_eq!(app.status, None);

        // A failed delete keeps the snippet on screen.
        tap(&mut app, KeyCode::Char('d'));
        tap(&mut app, KeyCode::Char('y'));
        assert!(
            app.status
                .as_deref()
                .is_some_and(|s| s.starts_with("Could not delete snippet"))
        );
        assert_eq!(titles(&app), ["keep"]);

        // A failed reload keeps the current list.
        app.reload(None);
        assert!(
            app.status
                .as_deref()
                .is_some_and(|s| s.starts_with("Could not load snippets"))
        );
        assert_eq!(titles(&app), ["keep"]);
    }

    #[test]
    fn error_message_is_shown_in_the_footer_until_the_next_key() {
        let mut app = app();
        tap(&mut app, KeyCode::Char('n'));
        save(&mut app);
        assert!(text_of(&screen(&mut app, 80, 8)).contains("Title cannot be empty"));

        type_text(&mut app, "x");
        assert_eq!(app.status, None);
    }

    #[test]
    fn navigation_stays_within_the_list() {
        let mut app = app();
        create_snippet(&mut app, "a", &["1"]);
        create_snippet(&mut app, "b", &["2"]);

        tap(&mut app, KeyCode::Up);
        tap(&mut app, KeyCode::Up);
        assert_eq!(app.list_state.selected(), Some(0));
        tap(&mut app, KeyCode::Char('j'));
        tap(&mut app, KeyCode::Char('j'));
        assert_eq!(app.list_state.selected(), Some(1));
    }

    #[test]
    fn empty_state_uses_the_dracula_background() {
        let buffer = screen(&mut app(), 60, 8);
        assert!(buffer.content().iter().all(|c| c.bg == theme::BACKGROUND));
        assert!(text_of(&buffer).contains("No snippets yet"));
    }

    #[test]
    fn shows_titles_and_the_selected_preview() {
        let mut app = app();
        create_snippet(&mut app, "greeting", &["println!(\"hi\");"]);

        let text = text_of(&screen(&mut app, 80, 8));
        assert!(text.contains("greeting"));
        assert!(text.contains("println!(\"hi\");"));
    }
}
