use std::io;

use ratatui::{
    DefaultTerminal, Frame,
    crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    layout::{Constraint, Layout, Position, Rect},
    text::Line,
    widgets::{Block, BorderType, List, ListItem, ListState, Paragraph},
};

use crate::db::{Snippet, Store};
use crate::theme;

const TAB_WIDTH: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Title,
    Body,
}

struct Form {
    title: String,
    body: String,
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
            title: String::new(),
            body: String::new(),
            focus: Field::Title,
        }
    }

    fn focused_text(&mut self) -> &mut String {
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
            KeyCode::Tab | KeyCode::Enter if self.focus == Field::Title => {
                self.focus = Field::Body;
            }
            KeyCode::Tab => self.body.push_str(&" ".repeat(TAB_WIDTH)),
            KeyCode::Enter => self.body.push('\n'),
            KeyCode::Backspace => {
                self.focused_text().pop();
            }
            // AltGr is reported as Ctrl+Alt on Windows, so it must still type.
            KeyCode::Char(c) if !ctrl || key.modifiers.contains(KeyModifiers::ALT) => {
                self.focused_text().push(c);
            }
            _ => {}
        }
        FormAction::None
    }
}

enum Mode {
    Browse,
    Create(Form),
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
            Mode::Create(form) => form.handle_key(key),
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
            FormAction::Save => self.save_new_snippet(),
        }
    }

    fn handle_browse_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.should_quit = true,
            KeyCode::Char('n') => {
                self.mode = Mode::Create(Form::new());
                self.status = None;
            }
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            _ => {}
        }
    }

    fn save_new_snippet(&mut self) {
        let Mode::Create(form) = &self.mode else {
            return;
        };
        let title = form.title.trim();
        if title.is_empty() {
            self.status = Some("Title cannot be empty".into());
            return;
        }
        match self.store.insert(title, &form.body) {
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
            Mode::Browse => "n: new  ↑/↓ j/k: move  q/Esc: quit",
            Mode::Create(_) => "Ctrl+S: save  Esc: cancel  Tab: next field  Shift+Tab: title",
        };
        let footer_text = match &self.status {
            Some(message) => Paragraph::new(message.as_str()).style(theme::error()),
            None => Paragraph::new(hint).style(theme::hint()),
        };
        frame.render_widget(footer_text, footer);

        if let Mode::Create(form) = &self.mode {
            render_form(frame, main, form);
        } else {
            self.render_browser(frame, main);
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

    frame.render_widget(
        Paragraph::new(form.title.as_str())
            .style(theme::base())
            .block(panel("Title", form.focus == Field::Title)),
        title_area,
    );

    // Keep the end of the body visible once it grows past the box.
    let body_lines = form.body.split('\n').count();
    let visible_lines = body_area.height.saturating_sub(2) as usize;
    let scroll = body_lines.saturating_sub(visible_lines);
    frame.render_widget(
        Paragraph::new(form.body.as_str())
            .style(theme::base())
            .scroll((scroll as u16, 0))
            .block(panel("Body", form.focus == Field::Body)),
        body_area,
    );

    let (field_area, column, row) = match form.focus {
        Field::Title => (title_area, form.title.chars().count(), 0),
        Field::Body => {
            let last_line = form.body.rsplit('\n').next().unwrap_or_default();
            (
                body_area,
                last_line.chars().count(),
                body_lines - 1 - scroll,
            )
        }
    };
    let x = (field_area.x + 1 + column as u16).min(field_area.right().saturating_sub(2));
    let y = field_area.y + 1 + row as u16;
    frame.set_cursor_position(Position::new(x, y));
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

        assert!(matches!(app.mode, Mode::Create(_)));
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
