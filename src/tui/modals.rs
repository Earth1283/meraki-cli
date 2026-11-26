use std::collections::HashMap;

use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, List, ListItem, Paragraph, Wrap};
use ratatui::Frame;

use crate::domain::analytics::class_grade_stats_with_whatif;
use crate::tui::app::{ActiveModal, ModalButtonAction, TuiApp};
use crate::tui::palette::{build_palette_entries, search_entries};

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let w = (r.width as u32 * percent_x as u32 / 100)
        .max(46)
        .min(r.width as u32) as u16;
    let h = (r.height as u32 * percent_y as u32 / 100)
        .max(12)
        .min(r.height as u32) as u16;
    let x = r.x + r.width.saturating_sub(w) / 2;
    let y = r.y + r.height.saturating_sub(h) / 2;
    Rect::new(x, y, w, h)
}

fn field_style(app: &TuiApp, focused: bool) -> Style {
    if focused {
        Style::default()
            .fg(app.theme.ink)
            .bg(app.theme.surface_active)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(app.theme.ink_dim)
    }
}

pub fn render_modal(f: &mut Frame, app: &mut TuiApp) {
    let Some(modal) = app.modal.clone() else {
        return;
    };
    let area = f.area();
    app.rects.modal_buttons.clear();

    match modal {
        ActiveModal::Login {
            email,
            password,
            invisible,
            focus,
            error,
        } => {
            let box_rect = centered_rect(54, 52, area);
            app.rects.modal = box_rect;
            f.render_widget(Clear, box_rect);
            let block = app.theme.modal_block("Sign in to Meraki");
            let inner = block.inner(box_rect);
            f.render_widget(block, box_rect);

            let masked: String = "•".repeat(password.chars().count());
            let mut lines = vec![
                Line::from(Span::styled(
                    format!("Auth store: {}", app.backend_name),
                    Style::default().fg(app.theme.ink_muted),
                )),
                Line::from(""),
                Line::from(vec![
                    Span::styled("  Email / user: ", Style::default().fg(app.theme.ink_dim)),
                    Span::styled(
                        if email.is_empty() {
                            "username@meraki.local"
                        } else {
                            &email
                        },
                        field_style(app, focus == 0),
                    ),
                ]),
                Line::from(vec![
                    Span::styled("  Password:     ", Style::default().fg(app.theme.ink_dim)),
                    Span::styled(
                        if masked.is_empty() { "••••••••" } else { &masked },
                        field_style(app, focus == 1),
                    ),
                ]),
                Line::from(vec![
                    Span::styled("  Invisible:    ", Style::default().fg(app.theme.ink_dim)),
                    Span::styled(
                        if invisible {
                            "[x] skip login_events"
                        } else {
                            "[ ] normal sign-in"
                        },
                        field_style(app, focus == 2),
                    ),
                ]),
                Line::from(""),
            ];
            if let Some(err) = error {
                lines.push(Line::from(Span::styled(
                    format!("  {err}"),
                    Style::default().fg(app.theme.bad),
                )));
            }
            lines.push(Line::from(Span::styled(
                "  Tab: next field · Space: toggle invisible · Enter: sign in · Esc: quit",
                Style::default().fg(app.theme.ink_muted),
            )));

            f.render_widget(
                Paragraph::new(lines).wrap(Wrap { trim: false }),
                inner,
            );
            let btn_rect = Rect::new(inner.x + 2, inner.y + inner.height.saturating_sub(2), 14, 1);
            f.render_widget(
                Paragraph::new(Span::styled(
                    "[ Sign In ]",
                    Style::default()
                        .fg(app.theme.accent)
                        .add_modifier(Modifier::BOLD),
                )),
                btn_rect,
            );
            app.rects
                .modal_buttons
                .push((ModalButtonAction::Submit, btn_rect));
        }

        ActiveModal::Mfa { code, error, .. } => {
            let box_rect = centered_rect(48, 36, area);
            app.rects.modal = box_rect;
            f.render_widget(Clear, box_rect);
            let block = app.theme.modal_block("Two-Factor Verification");
            let inner = block.inner(box_rect);
            f.render_widget(block, box_rect);

            let mut lines = vec![
                Line::from("  Enter your 6-digit authenticator code:"),
                Line::from(""),
                Line::from(Span::styled(
                    format!("  Code: {}", if code.is_empty() { "000000" } else { &code }),
                    field_style(app, true),
                )),
                Line::from(""),
            ];
            if let Some(err) = error {
                lines.push(Line::from(Span::styled(
                    format!("  {err}"),
                    Style::default().fg(app.theme.bad),
                )));
            }
            lines.push(Line::from(Span::styled(
                "  Enter: verify · Esc: back to login",
                Style::default().fg(app.theme.ink_muted),
            )));
            f.render_widget(Paragraph::new(lines), inner);
        }

        ActiveModal::Palette { query, selected } => {
            let box_rect = centered_rect(64, 58, area);
            app.rects.modal = box_rect;
            f.render_widget(Clear, box_rect);
            let block = app.theme.modal_block("Command Palette  (Ctrl+P)");
            let inner = block.inner(box_rect);
            f.render_widget(block, box_rect);

            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(2), Constraint::Min(1)])
                .split(inner);

            f.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(" > ", Style::default().fg(app.theme.accent)),
                    Span::styled(
                        if query.is_empty() {
                            "Type a command, class, assignment, or tab…"
                        } else {
                            &query
                        },
                        if query.is_empty() {
                            Style::default().fg(app.theme.ink_muted)
                        } else {
                            Style::default().fg(app.theme.ink)
                        },
                    ),
                ])),
                chunks[0],
            );

            let entries = build_palette_entries(app.dataset.as_ref());
            let matches = search_entries(&query, &entries, &app.palette_recents, 12);
            let items: Vec<ListItem> = matches
                .iter()
                .enumerate()
                .map(|(i, e)| {
                    let is_sel = i == selected;
                    let prefix = if is_sel { "▎ " } else { "  " };
                    let bg = if is_sel {
                        app.theme.surface_active
                    } else {
                        app.theme.modal_bg
                    };
                    ListItem::new(Line::from(vec![
                        Span::styled(prefix, Style::default().fg(app.theme.accent).bg(bg)),
                        Span::styled(
                            format!("{:<12} ", e.category),
                            Style::default().fg(app.theme.ink_muted).bg(bg),
                        ),
                        Span::styled(
                            e.label.clone(),
                            Style::default().fg(app.theme.ink).bg(bg),
                        ),
                        Span::styled(
                            if e.detail.is_empty() {
                                String::new()
                            } else {
                                format!("  · {}", e.detail)
                            },
                            Style::default().fg(app.theme.ink_dim).bg(bg),
                        ),
                    ]))
                })
                .collect();
            f.render_widget(List::new(items), chunks[1]);
        }

        ActiveModal::TurnIn {
            assignment,
            body,
            file_path,
            focus,
            error,
        } => {
            let box_rect = centered_rect(70, 68, area);
            app.rects.modal = box_rect;
            f.render_widget(Clear, box_rect);
            let title = format!("Turn In — {}", assignment.title);
            let block = app.theme.modal_block(&title);
            let inner = block.inner(box_rect);
            f.render_widget(block, box_rect);

            let mut lines = vec![
                Line::from(Span::styled(
                    format!(
                        "Due: {}  ·  Ctrl+E: open in $EDITOR  ·  Tab: switch field",
                        assignment.due_date.as_deref().unwrap_or("—")
                    ),
                    Style::default().fg(app.theme.ink_muted),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    "Response text:",
                    Style::default().fg(app.theme.ink_dim),
                )),
                Line::from(Span::styled(
                    if body.is_empty() {
                        "(empty — type here or press Ctrl+E for $EDITOR)"
                    } else {
                        &body
                    },
                    field_style(app, focus == 0),
                )),
                Line::from(""),
                Line::from(vec![
                    Span::styled("Attachment path: ", Style::default().fg(app.theme.ink_dim)),
                    Span::styled(
                        if file_path.is_empty() {
                            "(none)"
                        } else {
                            &file_path
                        },
                        field_style(app, focus == 1),
                    ),
                ]),
            ];
            if let Some(err) = error {
                lines.push(Line::from(Span::styled(
                    err,
                    Style::default().fg(app.theme.bad),
                )));
            }
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Min(4), Constraint::Length(2)])
                .split(inner);
            f.render_widget(
                Paragraph::new(lines).wrap(Wrap { trim: false }),
                chunks[0],
            );

            let btn_turnin = Rect::new(chunks[1].x + 1, chunks[1].y, 14, 1);
            let btn_draft = Rect::new(chunks[1].x + 17, chunks[1].y, 16, 1);
            let btn_cancel = Rect::new(chunks[1].x + 35, chunks[1].y, 12, 1);
            f.render_widget(
                Paragraph::new(Span::styled(
                    "[ Submit ]",
                    Style::default().fg(app.theme.good).add_modifier(Modifier::BOLD),
                )),
                btn_turnin,
            );
            f.render_widget(
                Paragraph::new(Span::styled(
                    "[ Save Draft ]",
                    Style::default().fg(app.theme.warn),
                )),
                btn_draft,
            );
            f.render_widget(
                Paragraph::new(Span::styled(
                    "[ Cancel ]",
                    Style::default().fg(app.theme.ink_muted),
                )),
                btn_cancel,
            );
            app.rects
                .modal_buttons
                .push((ModalButtonAction::Submit, btn_turnin));
            app.rects
                .modal_buttons
                .push((ModalButtonAction::Secondary, btn_draft));
            app.rects
                .modal_buttons
                .push((ModalButtonAction::Cancel, btn_cancel));
        }

        ActiveModal::Compose {
            recipients,
            recipient_idx,
            subject,
            body,
            notify,
            focus,
            error,
        } => {
            let box_rect = centered_rect(68, 66, area);
            app.rects.modal = box_rect;
            f.render_widget(Clear, box_rect);
            let block = app.theme.modal_block("Compose Message");
            let inner = block.inner(box_rect);
            f.render_widget(block, box_rect);

            let rec_name = recipients
                .get(recipient_idx)
                .map(|(_, n)| n.as_str())
                .unwrap_or("—");
            let mut lines = vec![
                Line::from(vec![
                    Span::styled("To (←/→): ", Style::default().fg(app.theme.ink_dim)),
                    Span::styled(rec_name, field_style(app, focus == 0)),
                ]),
                Line::from(vec![
                    Span::styled("Subject:  ", Style::default().fg(app.theme.ink_dim)),
                    Span::styled(
                        if subject.is_empty() {
                            "(subject)"
                        } else {
                            &subject
                        },
                        field_style(app, focus == 1),
                    ),
                ]),
                Line::from(Span::styled(
                    "Body (Ctrl+E for $EDITOR):",
                    Style::default().fg(app.theme.ink_dim),
                )),
                Line::from(Span::styled(
                    if body.is_empty() {
                        "(type message)"
                    } else {
                        &body
                    },
                    field_style(app, focus == 2),
                )),
                Line::from(vec![
                    Span::styled("Notify:   ", Style::default().fg(app.theme.ink_dim)),
                    Span::styled(
                        if notify { "[x] email/push notify" } else { "[ ] silent" },
                        field_style(app, focus == 3),
                    ),
                ]),
            ];
            if let Some(err) = error {
                lines.push(Line::from(Span::styled(
                    err,
                    Style::default().fg(app.theme.bad),
                )));
            }
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Min(4), Constraint::Length(2)])
                .split(inner);
            f.render_widget(
                Paragraph::new(lines).wrap(Wrap { trim: false }),
                chunks[0],
            );
            let btn_send = Rect::new(chunks[1].x + 1, chunks[1].y, 12, 1);
            let btn_cancel = Rect::new(chunks[1].x + 15, chunks[1].y, 12, 1);
            f.render_widget(
                Paragraph::new(Span::styled(
                    "[ Send ]",
                    Style::default().fg(app.theme.good).add_modifier(Modifier::BOLD),
                )),
                btn_send,
            );
            f.render_widget(
                Paragraph::new(Span::styled(
                    "[ Cancel ]",
                    Style::default().fg(app.theme.ink_muted),
                )),
                btn_cancel,
            );
            app.rects
                .modal_buttons
                .push((ModalButtonAction::Submit, btn_send));
            app.rects
                .modal_buttons
                .push((ModalButtonAction::Cancel, btn_cancel));
        }

        ActiveModal::Checkin { mood, note, focus } => {
            let box_rect = centered_rect(54, 42, area);
            app.rects.modal = box_rect;
            f.render_widget(Clear, box_rect);
            let block = app.theme.modal_block("Daily Check-in");
            let inner = block.inner(box_rect);
            f.render_widget(block, box_rect);

            let mood_bar: Vec<Span> = (1..=5)
                .map(|m| {
                    let s = format!(" [{m}] ");
                    if m == mood {
                        Span::styled(
                            s,
                            Style::default()
                                .fg(app.theme.accent_ink)
                                .bg(app.theme.accent)
                                .add_modifier(Modifier::BOLD),
                        )
                    } else {
                        Span::styled(s, Style::default().fg(app.theme.ink_dim))
                    }
                })
                .collect();
            let mut lines = vec![Line::from("Mood (1-5 or ←/→):"), Line::from(mood_bar), Line::from("")];
            lines.push(Line::from(vec![
                Span::styled("Note: ", Style::default().fg(app.theme.ink_dim)),
                Span::styled(
                    if note.is_empty() { "(optional)" } else { &note },
                    field_style(app, focus == 1),
                ),
            ]));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "Tab: switch · Enter: submit check-in · Esc: cancel",
                Style::default().fg(app.theme.ink_muted),
            )));
            f.render_widget(
                Paragraph::new(lines).wrap(Wrap { trim: false }),
                inner,
            );
        }

        ActiveModal::Portfolio {
            title,
            link,
            description,
            focus,
            error,
        } => {
            let box_rect = centered_rect(58, 48, area);
            app.rects.modal = box_rect;
            f.render_widget(Clear, box_rect);
            let block = app.theme.modal_block("Add Portfolio Artifact");
            let inner = block.inner(box_rect);
            f.render_widget(block, box_rect);

            let mut lines = vec![
                Line::from(vec![
                    Span::styled("Title: ", Style::default().fg(app.theme.ink_dim)),
                    Span::styled(
                        if title.is_empty() { "(required, >=2 chars)" } else { &title },
                        field_style(app, focus == 0),
                    ),
                ]),
                Line::from(vec![
                    Span::styled("Link:  ", Style::default().fg(app.theme.ink_dim)),
                    Span::styled(
                        if link.is_empty() { "(optional URL)" } else { &link },
                        field_style(app, focus == 1),
                    ),
                ]),
                Line::from(vec![
                    Span::styled("Desc:  ", Style::default().fg(app.theme.ink_dim)),
                    Span::styled(
                        if description.is_empty() { "(optional)" } else { &description },
                        field_style(app, focus == 2),
                    ),
                ]),
            ];
            if let Some(err) = error {
                lines.push(Line::from(Span::styled(
                    err,
                    Style::default().fg(app.theme.bad),
                )));
            }
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "Tab: next field · Enter: save · Esc: cancel",
                Style::default().fg(app.theme.ink_muted),
            )));
            f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
        }

        ActiveModal::Reminder {
            title,
            date,
            note,
            focus,
            error,
        } => {
            let box_rect = centered_rect(56, 44, area);
            app.rects.modal = box_rect;
            f.render_widget(Clear, box_rect);
            let block = app.theme.modal_block("Add Local Calendar Reminder");
            let inner = block.inner(box_rect);
            f.render_widget(block, box_rect);

            let mut lines = vec![
                Line::from(vec![
                    Span::styled("Title: ", Style::default().fg(app.theme.ink_dim)),
                    Span::styled(
                        if title.is_empty() { "(required)" } else { &title },
                        field_style(app, focus == 0),
                    ),
                ]),
                Line::from(vec![
                    Span::styled("Date:  ", Style::default().fg(app.theme.ink_dim)),
                    Span::styled(&date, field_style(app, focus == 1)),
                ]),
                Line::from(vec![
                    Span::styled("Note:  ", Style::default().fg(app.theme.ink_dim)),
                    Span::styled(
                        if note.is_empty() { "(optional)" } else { &note },
                        field_style(app, focus == 2),
                    ),
                ]),
            ];
            if let Some(err) = error {
                lines.push(Line::from(Span::styled(
                    err,
                    Style::default().fg(app.theme.bad),
                )));
            }
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "Tab: next field · Enter: save reminder · Esc: cancel",
                Style::default().fg(app.theme.ink_muted),
            )));
            f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
        }

        ActiveModal::Quiz {
            assessment,
            questions,
            current_q,
            answers,
            result,
            loading,
        } => {
            let box_rect = centered_rect(72, 68, area);
            app.rects.modal = box_rect;
            f.render_widget(Clear, box_rect);
            let title = format!("Quiz — {}", assessment.title);
            let block = app.theme.modal_block(&title);
            let inner = block.inner(box_rect);
            f.render_widget(block, box_rect);

            let mut lines = Vec::new();
            if loading {
                lines.push(Line::from("Loading quiz questions…"));
            } else if let Some(res) = result {
                lines.push(Line::from(Span::styled(
                    "Submitted!",
                    Style::default().fg(app.theme.good).add_modifier(Modifier::BOLD),
                )));
                lines.push(Line::from(format!(
                    "Auto score: {:?} / {:?}",
                    res.auto_score, res.total_points
                )));
                lines.push(Line::from(format!("Needs review: {}", res.needs_review)));
                lines.push(Line::from("Press Esc to close."));
            } else if questions.is_empty() {
                lines.push(Line::from("No questions available."));
            } else if let Some(q) = questions.get(current_q) {
                lines.push(Line::from(Span::styled(
                    format!("Question {} of {}", current_q + 1, questions.len()),
                    Style::default().fg(app.theme.accent),
                )));
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled(
                    q.display_prompt(),
                    Style::default().fg(app.theme.ink).add_modifier(Modifier::BOLD),
                )));
                lines.push(Line::from(""));
                let chosen = answers.get(&q.id).copied();
                for (i, opt) in q.display_options().iter().enumerate() {
                    let mark = if chosen == Some(i) { "●" } else { "○" };
                    lines.push(Line::from(format!("  [{i}] {mark} {opt}")));
                }
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled(
                    "0-9: pick choice · ←/→: prev/next question · Enter: submit quiz · Esc: close",
                    Style::default().fg(app.theme.ink_muted),
                )));
            }
            f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
        }

        ActiveModal::WhatIf {
            class_id,
            class_name,
            items,
            selected,
            input_buf,
        } => {
            let box_rect = centered_rect(68, 64, area);
            app.rects.modal = box_rect;
            f.render_widget(Clear, box_rect);
            let title = format!("What-If Simulator — {class_name}");
            let block = app.theme.modal_block(&title);
            let inner = block.inner(box_rect);
            f.render_widget(block, box_rect);

            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(2), Constraint::Min(1), Constraint::Length(2)])
                .split(inner);

            if let Some(ds) = &app.dataset {
                let mut map = HashMap::new();
                for (aid, _, _, ov) in &items {
                    if let Some(p) = ov {
                        map.insert(aid.clone(), *p);
                    }
                }
                let before = class_grade_stats_with_whatif(ds, &class_id, None, None);
                let after = class_grade_stats_with_whatif(ds, &class_id, Some(&map), None);
                f.render_widget(
                    Paragraph::new(Line::from(vec![
                        Span::styled("Actual: ", Style::default().fg(app.theme.ink_dim)),
                        Span::raw(
                            before
                                .current_pct
                                .map(|p| format!("{p:.1}%"))
                                .unwrap_or_else(|| "—".into()),
                        ),
                        Span::raw("   →   "),
                        Span::styled("Simulated: ", Style::default().fg(app.theme.ink_dim)),
                        Span::styled(
                            after
                                .current_pct
                                .map(|p| format!("{p:.1}%"))
                                .unwrap_or_else(|| "—".into()),
                            Style::default().fg(app.theme.accent).add_modifier(Modifier::BOLD),
                        ),
                    ])),
                    chunks[0],
                );
            }

            let list_items: Vec<ListItem> = items
                .iter()
                .enumerate()
                .map(|(i, (_, title, possible, ov))| {
                    let is_sel = i == selected;
                    let score = if is_sel && !input_buf.is_empty() {
                        format!("{input_buf}_/{possible:.0}")
                    } else if let Some(p) = ov {
                        format!("{p:.1}/{possible:.0}")
                    } else {
                        format!("—/{possible:.0}")
                    };
                    let bg = if is_sel {
                        app.theme.surface_active
                    } else {
                        app.theme.modal_bg
                    };
                    ListItem::new(Line::from(vec![
                        Span::styled(
                            if is_sel { "▎ " } else { "  " },
                            Style::default().fg(app.theme.accent).bg(bg),
                        ),
                        Span::styled(
                            format!("{:<38} ", title.chars().take(38).collect::<String>()),
                            Style::default().fg(app.theme.ink).bg(bg),
                        ),
                        Span::styled(score, Style::default().fg(app.theme.warn).bg(bg)),
                    ]))
                })
                .collect();
            f.render_widget(List::new(list_items), chunks[1]);
            f.render_widget(
                Paragraph::new(Span::styled(
                    "j/k: select · digits+Enter: override score · Backspace: clear · Esc: close",
                    Style::default().fg(app.theme.ink_muted),
                )),
                chunks[2],
            );
        }

        ActiveModal::Help { scroll } => {
            let box_rect = centered_rect(68, 72, area);
            app.rects.modal = box_rect;
            f.render_widget(Clear, box_rect);
            let block = app.theme.modal_block("Keyboard, Mouse & REPL Shortcuts");
            let inner = block.inner(box_rect);
            f.render_widget(block, box_rect);

            let help_lines = vec![
                Line::from(Span::styled("Navigation", Style::default().fg(app.theme.accent).add_modifier(Modifier::BOLD))),
                Line::from("  j / k / ↑ / ↓    Move selection        g / G        Top / bottom"),
                Line::from("  1..9, 0, -       Switch tab            [ / ]        Prev / next tab"),
                Line::from("  Tab / Shift+Tab  Cycle pane focus      b            Toggle sidebar"),
                Line::from("  Enter / l        Focus detail pane     h / Esc      Back / close"),
                Line::from(""),
                Line::from(Span::styled("Mouse", Style::default().fg(app.theme.accent).add_modifier(Modifier::BOLD))),
                Line::from("  Click sidebar    Switch tab            Click row    Select item"),
                Line::from("  Scroll wheel     Scroll hovered pane   Click button Trigger modal action"),
                Line::from(""),
                Line::from(Span::styled("Actions & Writes", Style::default().fg(app.theme.accent).add_modifier(Modifier::BOLD))),
                Line::from("  Ctrl+P / Ctrl+K  Command Palette       :            Open REPL bar"),
                Line::from("  /                Filter current view   r            Refresh from Meraki"),
                Line::from("  n                Context new (compose / checkin / portfolio / reminder / quiz)"),
                Line::from("  s                Turn in / draft selected assignment"),
                Line::from("  Ctrl+E           Open $EDITOR inside Turn-in / Compose"),
                Line::from("  m                Mark message thread read"),
                Line::from("  d                Download selected file / delete selected portfolio item"),
                Line::from("  w                Open What-If grade simulator"),
                Line::from("  q / Ctrl+C       Quit"),
            ];
            f.render_widget(
                Paragraph::new(help_lines)
                    .scroll((scroll, 0))
                    .wrap(Wrap { trim: false }),
                inner,
            );
        }
    }
}
