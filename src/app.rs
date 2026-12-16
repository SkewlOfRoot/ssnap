use std::io;

use ratatui::{
    DefaultTerminal, Frame,
    crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    layout::{Alignment, Constraint, Layout, Position, Rect},
    text::Line,
    widgets::{Block, BorderType, Clear, List, ListItem, ListState, Paragraph},
};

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
            KeyCode::Backspace => self.focused().backspace(),
            KeyCode::Delete => self.focused().delete(),
            KeyCode::Left => self.focused().move_left(),
            KeyCode::Right => self.focused().move_right(),
            KeyCode::Up => self.focused().move_up(),
            KeyCode::Down => self.focused().move_down(),
            KeyCode::Home => self.focused().move_home(),
            KeyCode::End => self.focused().move_end(),
            // AltGr is reported as Ctrl+Alt on Windows, so it must still type.
            KeyCode::Char(c) if !ctrl || key.modifiers.contains(KeyModifiers::ALT) => {
                self.focused().insert_char(c);
            }
            _ => {}
        }
        FormAction::None
    }
}

enum Mode {
    Browse,
    Form(Form),
    ConfirmDelete(i64),
}

pub struct App {
    store: Store,
    snippets: Vec<Snippet>,
    list_state: ListState,
    mode: Mode,
    status: Option<String>,
    should_quit: bool,
}

impl App {
    pub fn new(store: Store) -> Self {
        let mut app = Self {
            store,
            snippets: Vec::new(),
            list_state: ListState::default(),
            mode: Mode::Browse,
            status: None,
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

    /// Reloads snippets from the store, selecting `select_id` if given and
    /// otherwise keeping the current position.
    fn reload(&mut self, select_id: Option<i64>) {
        match self.store.list() {
            Ok(snippets) => self.snippets = snippets,
            Err(e) => {
                self.status = Some(format!("Could not load snippets: {e}"));
                return;
            }
        }
        let selected = select_id
            .and_then(|id| self.snippets.iter().position(|s| s.id == id))
            .or(self.list_state.selected())
            .map(|i| i.min(self.snippets.len().saturating_sub(1)))
            .filter(|_| !self.snippets.is_empty());
        self.list_state.select(selected);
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
        let action = match &mut self.mode {
            Mode::Form(form) => form.handle_key(key),
            Mode::ConfirmDelete(id) => {
                let id = *id;
                self.handle_confirm_delete_key(id, key);
                return;
            }
            Mode::Browse => {
                self.handle_browse_key(key);
                return;
            }
        };
        match action {
            FormAction::None => {}
            FormAction::Cancel => {
                self.mode = Mode::Browse;
                self.status = None;
            }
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
            KeyCode::Char('q') | KeyCode::Esc => self.should_quit = true,
            KeyCode::Char('n') => {
                self.mode = Mode::Form(Form::new());
                self.status = None;
            }
            KeyCode::Char('e') | KeyCode::Enter => {
                if let Some(snippet) = self.selected_snippet() {
                    self.mode = Mode::Form(Form::edit(snippet));
                    self.status = None;
                }
            }
            KeyCode::Char('d') | KeyCode::Delete => {
                if let Some(snippet) = self.selected_snippet() {
                    self.mode = Mode::ConfirmDelete(snippet.id);
                    self.status = None;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            _ => {}
        }
    }

    fn handle_confirm_delete_key(&mut self, id: i64, key: KeyEvent) {
        match key.code {
            KeyCode::Char('y') => {
                self.mode = Mode::Browse;
                match self.store.delete(id) {
                    Ok(()) => {
                        self.status = None;
                        self.reload(None);
                    }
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
        match saved {
            Ok(id) => {
                self.mode = Mode::Browse;
                self.status = None;
                self.reload(Some(id));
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
            Mode::Browse => "n: new  e: edit  d: delete  ↑/↓ j/k: move  q/Esc: quit",
            Mode::Form(_) => "Ctrl+S: save  Esc: cancel  Tab: next field  Shift+Tab: title",
            Mode::ConfirmDelete(_) => "y: delete  n/Esc: cancel",
        };
        let footer_text = match &self.status {
            Some(message) => Paragraph::new(message.as_str()).style(theme::error()),
            None => Paragraph::new(hint).style(theme::hint()),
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
        let [list_area, preview_area] =
            Layout::horizontal([Constraint::Percentage(35), Constraint::Percentage(65)])
                .areas(area);

        let items: Vec<ListItem> = self
            .snippets
            .iter()
            .map(|s| ListItem::new(s.title.as_str()))
            .collect();
        let list = List::new(items)
            .block(panel("ssnap", true))
            .highlight_style(theme::selected())
            .highlight_symbol("▶ ");
        frame.render_stateful_widget(list, list_area, &mut self.list_state);

        let preview = match self
            .list_state
            .selected()
            .and_then(|i| self.snippets.get(i))
        {
            Some(snippet) => snippet.body.as_str(),
            None => "No snippets yet. Press n to create one.",
        };
        frame.render_widget(
            Paragraph::new(preview)
                .style(theme::base())
                .block(panel("Preview", false)),
            preview_area,
        );
    }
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
