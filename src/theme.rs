//! Dracula color palette: https://draculatheme.com/contribute

use ratatui::style::{Color, Modifier, Style};

pub const BACKGROUND: Color = Color::Rgb(0x28, 0x2a, 0x36);
pub const CURRENT_LINE: Color = Color::Rgb(0x44, 0x47, 0x5a);
pub const FOREGROUND: Color = Color::Rgb(0xf8, 0xf8, 0xf2);
pub const COMMENT: Color = Color::Rgb(0x62, 0x72, 0xa4);
pub const PURPLE: Color = Color::Rgb(0xbd, 0x93, 0xf9);
pub const PINK: Color = Color::Rgb(0xff, 0x79, 0xc6);
pub const RED: Color = Color::Rgb(0xff, 0x55, 0x55);
pub const GREEN: Color = Color::Rgb(0x50, 0xfa, 0x7b);

/// Base style applied to the whole screen.
pub fn base() -> Style {
    Style::new().fg(FOREGROUND).bg(BACKGROUND)
}

pub fn border() -> Style {
    Style::new().fg(PURPLE).bg(BACKGROUND)
}

pub fn title() -> Style {
    Style::new()
        .fg(PINK)
        .bg(BACKGROUND)
        .add_modifier(Modifier::BOLD)
}

pub fn hint() -> Style {
    Style::new().fg(COMMENT).bg(BACKGROUND)
}

pub fn focused_border() -> Style {
    Style::new().fg(PINK).bg(BACKGROUND)
}

pub fn selected() -> Style {
    Style::new()
        .fg(FOREGROUND)
        .bg(CURRENT_LINE)
        .add_modifier(Modifier::BOLD)
}

pub fn error() -> Style {
    Style::new().fg(RED).bg(BACKGROUND)
}

pub fn success() -> Style {
    Style::new().fg(GREEN).bg(BACKGROUND)
}
