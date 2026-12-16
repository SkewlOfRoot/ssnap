mod theme;

use std::io;

use ratatui::{
    DefaultTerminal, Frame,
    crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    layout::{Alignment, Constraint, Layout},
    text::Line,
    widgets::{Block, BorderType, Paragraph},
};

#[derive(Default)]
struct App {
    should_quit: bool,
}

impl App {
    fn run(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        while !self.should_quit {
            terminal.draw(|frame| self.draw(frame))?;
            if let Event::Key(key) = event::read()? {
                self.handle_key(key);
            }
        }
        Ok(())
    }

    fn handle_key(&mut self, key: KeyEvent) {
        // Windows reports both press and release events.
        if key.kind != KeyEventKind::Press {
            return;
        }
        match (key.code, key.modifiers) {
            (KeyCode::Char('q'), _) | (KeyCode::Esc, _) => self.should_quit = true,
            (KeyCode::Char('c'), KeyModifiers::CONTROL) => self.should_quit = true,
            _ => {}
        }
    }

    fn draw(&self, frame: &mut Frame) {
        let area = frame.area();
        frame.render_widget(Block::new().style(theme::base()), area);

        let [main, footer] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);

        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(theme::border())
            .title(Line::styled(" ssnap ", theme::title()))
            .style(theme::base());
        let body = Paragraph::new("Your code snippets will appear here.")
            .alignment(Alignment::Center)
            .block(block);
        frame.render_widget(body, main);

        let hint = Paragraph::new("q / Esc: quit").style(theme::hint());
        frame.render_widget(hint, footer);
    }
}

fn main() -> io::Result<()> {
    // `ratatui::run` restores the terminal on exit, errors, and panics.
    ratatui::run(|terminal| App::default().run(terminal))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    #[test]
    fn quits_on_q_esc_and_ctrl_c() {
        for key in [
            press(KeyCode::Char('q'), KeyModifiers::NONE),
            press(KeyCode::Esc, KeyModifiers::NONE),
            press(KeyCode::Char('c'), KeyModifiers::CONTROL),
        ] {
            let mut app = App::default();
            app.handle_key(key);
            assert!(app.should_quit, "{key:?} should quit");
        }
    }

    #[test]
    fn renders_with_dracula_background() {
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(40, 5))
            .expect("test terminal");
        terminal
            .draw(|frame| App::default().draw(frame))
            .expect("draw");
        let buffer = terminal.backend().buffer();
        assert!(
            buffer
                .content()
                .iter()
                .all(|cell| cell.bg == theme::BACKGROUND)
        );
        assert!(buffer.content().iter().any(|cell| cell.symbol() == "s"));
    }

    #[test]
    fn ignores_other_keys_and_key_releases() {
        let mut app = App::default();
        app.handle_key(press(KeyCode::Char('x'), KeyModifiers::NONE));
        let mut release = press(KeyCode::Char('q'), KeyModifiers::NONE);
        release.kind = KeyEventKind::Release;
        app.handle_key(release);
        assert!(!app.should_quit);
    }
}
