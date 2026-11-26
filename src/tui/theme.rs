use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, BorderType, Borders};

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub name: &'static str,
    pub bg: Color,
    pub surface_active: Color,
    pub modal_bg: Color,
    pub border: Color,
    pub border_focus: Color,
    pub ink: Color,
    pub ink_dim: Color,
    pub ink_muted: Color,
    pub accent: Color,
    pub accent_ink: Color,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
}

impl Theme {
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "paper" | "light" => Self::paper(),
            "mono" | "monochrome" => Self::mono(),
            _ => Self::linear(),
        }
    }

    /// Studio dark palette (default) — crisp typography, hairline borders, single indigo accent.
    pub fn linear() -> Self {
        Self {
            name: "default",
            bg: Color::Reset,
            surface_active: Color::Rgb(28, 30, 38),
            modal_bg: Color::Rgb(16, 17, 22),
            border: Color::Rgb(58, 62, 76),
            border_focus: Color::Rgb(129, 140, 248),
            ink: Color::Rgb(242, 244, 248),
            ink_dim: Color::Rgb(148, 155, 174),
            ink_muted: Color::Rgb(96, 102, 120),
            accent: Color::Rgb(129, 140, 248),
            accent_ink: Color::Rgb(17, 19, 26),
            good: Color::Rgb(74, 222, 128),
            warn: Color::Rgb(251, 191, 36),
            bad: Color::Rgb(248, 113, 113),
        }
    }

    /// Clean editorial light theme.
    pub fn paper() -> Self {
        Self {
            name: "paper",
            bg: Color::Reset,
            surface_active: Color::Rgb(234, 238, 248),
            modal_bg: Color::Rgb(249, 249, 246),
            border: Color::Rgb(205, 208, 216),
            border_focus: Color::Rgb(37, 99, 235),
            ink: Color::Rgb(18, 20, 24),
            ink_dim: Color::Rgb(86, 92, 106),
            ink_muted: Color::Rgb(138, 144, 158),
            accent: Color::Rgb(37, 99, 235),
            accent_ink: Color::Rgb(255, 255, 255),
            good: Color::Rgb(22, 163, 74),
            warn: Color::Rgb(202, 138, 4),
            bad: Color::Rgb(220, 38, 38),
        }
    }

    /// Warm monochrome typographic theme.
    pub fn mono() -> Self {
        Self {
            name: "mono",
            bg: Color::Reset,
            surface_active: Color::Rgb(38, 37, 35),
            modal_bg: Color::Rgb(22, 21, 20),
            border: Color::Rgb(68, 64, 60),
            border_focus: Color::Rgb(231, 229, 228),
            ink: Color::Rgb(245, 245, 244),
            ink_dim: Color::Rgb(168, 162, 158),
            ink_muted: Color::Rgb(120, 113, 108),
            accent: Color::Rgb(231, 229, 228),
            accent_ink: Color::Rgb(24, 24, 24),
            good: Color::Rgb(163, 230, 53),
            warn: Color::Rgb(250, 204, 21),
            bad: Color::Rgb(248, 113, 113),
        }
    }

    pub fn block<'a>(&self, title: &'a str, focused: bool) -> Block<'a> {
        let border_style = if focused {
            Style::default().fg(self.border_focus)
        } else {
            Style::default().fg(self.border)
        };
        let title_style = if focused {
            Style::default()
                .fg(self.ink)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(self.ink_dim)
        };
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(border_style)
            .title(format!(" {title} "))
            .title_style(title_style)
            .style(Style::default().bg(self.bg).fg(self.ink))
    }

    pub fn modal_block<'a>(&self, title: &'a str) -> Block<'a> {
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(self.border_focus))
            .title(format!(" {title} "))
            .title_style(
                Style::default()
                    .fg(self.accent)
                    .add_modifier(Modifier::BOLD),
            )
            .style(Style::default().bg(self.modal_bg).fg(self.ink))
    }

    pub fn pct_color(&self, pct: f64) -> Color {
        if pct >= 87.0 {
            self.good
        } else if pct >= 73.0 {
            self.warn
        } else {
            self.bad
        }
    }
}
