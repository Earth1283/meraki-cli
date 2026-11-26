use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, Paragraph, Wrap};
use ratatui::Frame;

use crate::domain::analytics::class_grade_stats;
use crate::domain::grading::overall_grade;
use crate::domain::marks::mark_code;
use crate::domain::submission::annotation_runs;
use crate::tui::app::{FocusPane, ListRow, RowTone, Tab, TuiApp};
use crate::tui::modals::render_modal;

fn tone_color(app: &TuiApp, tone: RowTone) -> ratatui::style::Color {
    match tone {
        RowTone::Normal => app.theme.ink,
        RowTone::Accent => app.theme.accent,
        RowTone::Good => app.theme.good,
        RowTone::Warn => app.theme.warn,
        RowTone::Bad => app.theme.bad,
        RowTone::Muted => app.theme.ink_muted,
    }
}

pub fn render(f: &mut Frame, app: &mut TuiApp) {
    let area = f.area();
    let drawer_h = if app.repl_drawer_open && !app.repl_output.is_empty() {
        (app.repl_output.len() as u16 + 2).min(10)
    } else {
        0
    };

    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(6),
            Constraint::Length(drawer_h),
            Constraint::Length(1),
        ])
        .split(area);

    render_header(f, app, root[0]);
    render_body(f, app, root[1]);
    if drawer_h > 0 {
        render_repl_drawer(f, app, root[2]);
    }
    app.rects.footer = root[3];
    render_footer(f, app, root[3]);
    render_modal(f, app);
}

fn render_header(f: &mut Frame, app: &TuiApp, area: Rect) {
    let mut spans = vec![
        Span::styled(
            " meraki ",
            Style::default()
                .fg(app.theme.accent_ink)
                .bg(app.theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
    ];

    if let Some(ds) = &app.dataset {
        let name = if ds.own_student_name.is_empty() {
            "Student"
        } else {
            &ds.own_student_name
        };
        spans.push(Span::styled(
            name,
            Style::default()
                .fg(app.theme.ink)
                .add_modifier(Modifier::BOLD),
        ));
        if let Some(ov) = overall_grade(ds, app.config.ui.grading_scale) {
            spans.push(Span::styled("  ·  ", Style::default().fg(app.theme.ink_muted)));
            spans.push(Span::styled(
                format!("{:.1}% {}", ov.pct, ov.letter),
                Style::default().fg(app.theme.pct_color(ov.pct)),
            ));
            if let Some(gpa) = ov.gpa {
                spans.push(Span::styled(
                    format!(" ({gpa:.2} GPA)"),
                    Style::default().fg(app.theme.ink_dim),
                ));
            }
        }
        let unread = ds.unread_count();
        if unread > 0 {
            spans.push(Span::styled("  ·  ", Style::default().fg(app.theme.ink_muted)));
            spans.push(Span::styled(
                format!("{unread} unread"),
                Style::default().fg(app.theme.warn),
            ));
        }
    } else {
        spans.push(Span::styled(
            if app.logged_in { "Loading…" } else { "Signed out" },
            Style::default().fg(app.theme.ink_dim),
        ));
    }

    if !app.filter_text.is_empty() {
        spans.push(Span::styled(
            format!("  [filter: {}]", app.filter_text),
            Style::default().fg(app.theme.accent),
        ));
    }

    if app.busy {
        spans.push(Span::styled(
            format!("  {} syncing", app.spinner_glyph()),
            Style::default().fg(app.theme.accent),
        ));
    }

    spans.push(Span::styled(
        format!("  [{}]", app.backend_name),
        Style::default().fg(app.theme.ink_muted),
    ));

    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_body(f: &mut Frame, app: &mut TuiApp, area: Rect) {
    let show_sidebar = app.sidebar_open && area.width >= 68;
    let show_detail = app.detail_open && area.width >= 100;

    let mut constraints = Vec::new();
    if show_sidebar {
        constraints.push(Constraint::Length(22));
    }
    constraints.push(Constraint::Percentage(if show_detail { 48 } else { 100 }));
    if show_detail {
        constraints.push(Constraint::Percentage(52));
    }

    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(constraints)
        .split(area);

    let mut idx = 0;
    app.rects.tab_rects.clear();
    if show_sidebar {
        app.rects.sidebar = panes[idx];
        render_sidebar(f, app, panes[idx]);
        idx += 1;
    } else {
        app.rects.sidebar = Rect::default();
    }

    app.rects.list = panes[idx];
    render_list_pane(f, app, panes[idx]);
    idx += 1;

    if show_detail {
        app.rects.detail = panes[idx];
        render_detail_pane(f, app, panes[idx]);
    } else {
        app.rects.detail = Rect::default();
    }
}

fn render_sidebar(f: &mut Frame, app: &mut TuiApp, area: Rect) {
    let block = app.theme.block("Sections", app.focus == FocusPane::Sidebar);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let items: Vec<ListItem> = Tab::ALL
        .iter()
        .enumerate()
        .map(|(i, tab)| {
            let active = *tab == app.tab;
            let bg = if active {
                app.theme.surface_active
            } else {
                app.theme.bg
            };
            let prefix = if active { "▎" } else { " " };
            let title_style = if active {
                Style::default()
                    .fg(app.theme.ink)
                    .bg(bg)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(app.theme.ink_dim).bg(bg)
            };
            let count = sidebar_count(app, *tab);
            let mut spans = vec![
                Span::styled(prefix, Style::default().fg(app.theme.accent).bg(bg)),
                Span::styled(
                    format!(" {} ", tab.hotkey()),
                    Style::default().fg(app.theme.ink_muted).bg(bg),
                ),
                Span::styled(format!("{:<12}", tab.title()), title_style),
            ];
            if let Some(n) = count {
                spans.push(Span::styled(
                    format!("{n:>3}"),
                    Style::default().fg(app.theme.ink_muted).bg(bg),
                ));
            }
            if i < inner.height as usize {
                app.rects
                    .tab_rects
                    .push((i, Rect::new(inner.x, inner.y + i as u16, inner.width, 1)));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();

    f.render_widget(List::new(items), inner);
}

fn sidebar_count(app: &TuiApp, tab: Tab) -> Option<usize> {
    let ds = app.dataset.as_ref()?;
    match tab {
        Tab::Classes => Some(ds.classes.len()),
        Tab::Assignments => Some(ds.assignments.len()),
        Tab::Grades => Some(ds.grades.len()),
        Tab::Announcements => Some(ds.announcements.len()),
        Tab::Messages => Some(ds.unread_count()),
        Tab::Portfolio => Some(ds.portfolio.len()),
        _ => None,
    }
}

fn render_list_pane(f: &mut Frame, app: &mut TuiApp, area: Rect) {
    let rows = app.current_rows();
    let title = format!("{} ({})", app.tab.title(), rows.len());
    let block = app.theme.block(&title, app.focus == FocusPane::List);
    let inner = block.inner(area);
    f.render_widget(block, area);

    app.rects.list_rows.clear();
    if rows.is_empty() {
        let msg = if app.dataset.is_none() {
            if app.logged_in {
                "Fetching your Meraki data…"
            } else {
                "Sign in to load your Meraki data."
            }
        } else {
            "Nothing matches the current view."
        };
        f.render_widget(
            Paragraph::new(Span::styled(msg, Style::default().fg(app.theme.ink_muted))),
            inner,
        );
        return;
    }

    let visible_h = inner.height as usize;
    let start = if app.selected_idx >= visible_h && visible_h > 0 {
        app.selected_idx + 1 - visible_h
    } else {
        0
    };

    let items: Vec<ListItem> = rows
        .iter()
        .enumerate()
        .skip(start)
        .take(visible_h.max(1))
        .map(|(row_idx, r)| {
            let is_sel = row_idx == app.selected_idx;
            let bg = if is_sel {
                app.theme.surface_active
            } else {
                app.theme.bg
            };
            let prefix = if is_sel { "▎ " } else { "  " };
            let badge_w = r.badge.chars().count();
            let avail = inner.width as usize;
            let max_title = avail.saturating_sub(badge_w + 6).max(10);
            let title_cut: String = r.title.chars().take(max_title).collect();
            let gap = avail
                .saturating_sub(2 + title_cut.chars().count() + badge_w + 1)
                .max(1);

            let line = Line::from(vec![
                Span::styled(prefix, Style::default().fg(app.theme.accent).bg(bg)),
                Span::styled(
                    title_cut,
                    Style::default()
                        .fg(if is_sel { app.theme.ink } else { app.theme.ink_dim })
                        .bg(bg)
                        .add_modifier(if is_sel { Modifier::BOLD } else { Modifier::empty() }),
                ),
                Span::styled(" ".repeat(gap), Style::default().bg(bg)),
                Span::styled(
                    r.badge.clone(),
                    Style::default().fg(tone_color(app, r.tone)).bg(bg),
                ),
            ]);

            let y_offset = (row_idx - start) as u16;
            app.rects
                .list_rows
                .push((row_idx, Rect::new(inner.x, inner.y + y_offset, inner.width, 1)));
            ListItem::new(line)
        })
        .collect();

    f.render_widget(List::new(items), inner);
}

fn render_detail_pane(f: &mut Frame, app: &TuiApp, area: Rect) {
    let block = app.theme.block("Detail", app.focus == FocusPane::Detail);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let rows = app.current_rows();
    let Some(row) = rows.get(app.selected_idx) else {
        f.render_widget(
            Paragraph::new(Span::styled(
                "Select an item to inspect.",
                Style::default().fg(app.theme.ink_muted),
            )),
            inner,
        );
        return;
    };

    let lines = build_detail_lines(app, row);
    f.render_widget(
        Paragraph::new(lines)
            .scroll((app.detail_scroll, 0))
            .wrap(Wrap { trim: false }),
        inner,
    );
}

fn build_detail_lines(app: &TuiApp, row: &ListRow) -> Vec<Line<'static>> {
    let Some(ds) = &app.dataset else {
        return Vec::new();
    };
    let mut lines = Vec::new();

    match app.tab {
        Tab::Overview | Tab::Assignments => {
            if let Some(a) = ds.assignments.iter().find(|x| x.id == row.id) {
                lines.push(Line::from(Span::styled(
                    a.title.clone(),
                    Style::default()
                        .fg(app.theme.ink)
                        .add_modifier(Modifier::BOLD),
                )));
                lines.push(Line::from(Span::styled(
                    format!(
                        "{}  ·  Due: {}  ·  {} pts  ·  Mode: {}",
                        ds.class_name(&a.class_id),
                        a.due_date.as_deref().unwrap_or("—"),
                        a.points_possible
                            .map(|p| format!("{p:.0}"))
                            .unwrap_or_else(|| "—".into()),
                        a.submission_mode.as_deref().unwrap_or("—"),
                    ),
                    Style::default().fg(app.theme.ink_dim),
                )));
                lines.push(Line::from(""));
                if let Some(desc) = &a.description {
                    lines.push(Line::from(desc.clone()));
                    lines.push(Line::from(""));
                }
                if let Some(g) = ds.grades.iter().find(|g| g.assignment_id == a.id) {
                    let score = g
                        .points_earned
                        .map(|p| format!("{p:.1}"))
                        .or_else(|| mark_code(g.comment.as_deref()))
                        .unwrap_or_else(|| "—".into());
                    lines.push(Line::from(Span::styled(
                        format!("Grade: {score}"),
                        Style::default().fg(app.theme.good),
                    )));
                    if let Some(c) = &g.comment {
                        lines.push(Line::from(format!("Comment: {c}")));
                    }
                    lines.push(Line::from(""));
                }
                if let Some(s) = ds
                    .assignment_submissions
                    .iter()
                    .find(|s| s.assignment_id == a.id)
                {
                    lines.push(Line::from(Span::styled(
                        format!(
                            "Submission status: {}",
                            s.status.as_deref().unwrap_or("—")
                        ),
                        Style::default().fg(app.theme.accent),
                    )));
                    if let Some(f) = s.file_uploads.as_ref().and_then(|f| f.file_name.as_deref()) {
                        lines.push(Line::from(format!("Attached file: {f}")));
                    }
                    if let Some(body) = &s.body {
                        lines.push(Line::from(""));
                        if let Some(anns) = app.annotations_cache.get(&s.id) {
                            let runs = annotation_runs(body, anns);
                            let spans: Vec<Span<'static>> = runs
                                .into_iter()
                                .map(|r| {
                                    if r.marks.is_empty() {
                                        Span::raw(r.text)
                                    } else {
                                        Span::styled(
                                            r.text,
                                            Style::default()
                                                .fg(app.theme.warn)
                                                .add_modifier(Modifier::UNDERLINED),
                                        )
                                    }
                                })
                                .collect();
                            lines.push(Line::from(spans));
                        } else {
                            lines.push(Line::from(body.clone()));
                        }
                    }
                }
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled(
                    "Press `s` to turn in or edit draft",
                    Style::default().fg(app.theme.ink_muted),
                )));
            }
        }
        Tab::Classes => {
            if let Some(c) = ds.classes.iter().find(|x| x.id == row.id) {
                let st = class_grade_stats(ds, &c.id);
                lines.push(Line::from(Span::styled(
                    c.name.clone(),
                    Style::default().fg(app.theme.ink).add_modifier(Modifier::BOLD),
                )));
                lines.push(Line::from(format!(
                    "Teacher: {}  ·  Room: {}  ·  Term: {}",
                    c.teacher_name.as_deref().unwrap_or("—"),
                    c.room.as_deref().unwrap_or("—"),
                    c.term.as_deref().unwrap_or("—")
                )));
                if let Some(p) = st.current_pct {
                    lines.push(Line::from(Span::styled(
                        format!("Current Grade: {p:.1}%"),
                        Style::default().fg(app.theme.pct_color(p)),
                    )));
                }
                if !st.category_breakdown.is_empty() {
                    lines.push(Line::from(""));
                    lines.push(Line::from(Span::styled(
                        "Categories",
                        Style::default().fg(app.theme.accent),
                    )));
                    for cat in &st.category_breakdown {
                        lines.push(Line::from(format!(
                            "  {:<16} {:>5.1}/{:<5.1} ({:.1}%)",
                            cat.category, cat.earned, cat.possible, cat.pct
                        )));
                    }
                }
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled(
                    "Press `w` to open What-If simulator",
                    Style::default().fg(app.theme.ink_muted),
                )));
            }
        }
        Tab::Grades => {
            if let Some(g) = ds.grades.iter().find(|x| x.id == row.id) {
                lines.push(Line::from(Span::styled(
                    row.title.clone(),
                    Style::default().fg(app.theme.ink).add_modifier(Modifier::BOLD),
                )));
                lines.push(Line::from(format!("Score: {}", row.badge)));
                if let Some(c) = &g.comment {
                    lines.push(Line::from(""));
                    lines.push(Line::from(format!("Teacher comment: {c}")));
                }
                if let Some(dt) = &g.updated_at {
                    lines.push(Line::from(Span::styled(
                        format!("Updated: {dt}"),
                        Style::default().fg(app.theme.ink_muted),
                    )));
                }
            }
        }
        Tab::Announcements => {
            if let Some(a) = ds.announcements.iter().find(|x| x.id == row.id) {
                lines.push(Line::from(Span::styled(
                    a.title.clone(),
                    Style::default().fg(app.theme.ink).add_modifier(Modifier::BOLD),
                )));
                lines.push(Line::from(Span::styled(
                    a.created_at.clone(),
                    Style::default().fg(app.theme.ink_muted),
                )));
                lines.push(Line::from(""));
                lines.push(Line::from(a.body.clone()));
            }
        }
        Tab::Messages => {
            let pid = &row.id;
            let partner = ds.participant_name(pid);
            lines.push(Line::from(Span::styled(
                format!("Thread with {partner}"),
                Style::default().fg(app.theme.ink).add_modifier(Modifier::BOLD),
            )));
            lines.push(Line::from(Span::styled(
                "Press `n` to reply · `m` to mark thread read",
                Style::default().fg(app.theme.ink_muted),
            )));
            lines.push(Line::from(""));
            let mut thread: Vec<_> = ds
                .messages
                .iter()
                .filter(|m| {
                    (m.sender_id == *pid && m.recipient_id == ds.own_user_id)
                        || (m.recipient_id == *pid && m.sender_id == ds.own_user_id)
                })
                .collect();
            thread.sort_by(|a, b| a.created_at.cmp(&b.created_at));
            for m in thread {
                let who = if m.sender_id == ds.own_user_id {
                    "You"
                } else {
                    &partner
                };
                lines.push(Line::from(Span::styled(
                    format!(
                        "{who} · {} · {}",
                        m.created_at.chars().take(16).collect::<String>(),
                        m.subject.as_deref().unwrap_or("")
                    ),
                    Style::default().fg(app.theme.accent),
                )));
                lines.push(Line::from(m.body.clone()));
                lines.push(Line::from(""));
            }
        }
        Tab::Portfolio => {
            if let Some(p) = ds.portfolio.iter().find(|x| x.id == row.id) {
                lines.push(Line::from(Span::styled(
                    p.title.clone(),
                    Style::default().fg(app.theme.ink).add_modifier(Modifier::BOLD),
                )));
                if let Some(link) = &p.link {
                    lines.push(Line::from(Span::styled(
                        link.clone(),
                        Style::default().fg(app.theme.accent),
                    )));
                }
                if let Some(desc) = &p.description {
                    lines.push(Line::from(""));
                    lines.push(Line::from(desc.clone()));
                }
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled(
                    "Press `n` to add · `d` to delete",
                    Style::default().fg(app.theme.ink_muted),
                )));
            }
        }
        Tab::FilesQuizzes => {
            if let Some(qid) = row.id.strip_prefix("quiz:") {
                if let Some(a) = ds.assessments.iter().find(|x| x.id == qid) {
                    lines.push(Line::from(Span::styled(
                        a.title.clone(),
                        Style::default().fg(app.theme.ink).add_modifier(Modifier::BOLD),
                    )));
                    if let Some(inst) = &a.instructions {
                        lines.push(Line::from(""));
                        lines.push(Line::from(inst.clone()));
                    }
                    lines.push(Line::from(""));
                    lines.push(Line::from(Span::styled(
                        "Press `n` or Enter to take quiz",
                        Style::default().fg(app.theme.ink_muted),
                    )));
                }
            } else if let Some(fid) = row.id.strip_prefix("file:") {
                if let Some(f) = ds.file_uploads.iter().find(|x| x.id == fid) {
                    lines.push(Line::from(Span::styled(
                        f.file_name.clone(),
                        Style::default().fg(app.theme.ink).add_modifier(Modifier::BOLD),
                    )));
                    lines.push(Line::from(format!("Storage path: {}", f.storage_path)));
                    lines.push(Line::from(""));
                    lines.push(Line::from(Span::styled(
                        "Press `d` to download to current directory",
                        Style::default().fg(app.theme.ink_muted),
                    )));
                }
            }
        }
        _ => {
            lines.push(Line::from(Span::styled(
                row.title.clone(),
                Style::default().fg(app.theme.ink).add_modifier(Modifier::BOLD),
            )));
            lines.push(Line::from(row.badge.clone()));
            if !row.subtitle.is_empty() {
                lines.push(Line::from(""));
                lines.push(Line::from(row.subtitle.clone()));
            }
        }
    }

    lines
}

fn render_repl_drawer(f: &mut Frame, app: &TuiApp, area: Rect) {
    let block = app.theme.block("REPL Output (Esc to close)", false);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let lines: Vec<Line> = app
        .repl_output
        .iter()
        .rev()
        .take(inner.height as usize)
        .rev()
        .map(|l| Line::from(l.clone()))
        .collect();
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn render_footer(f: &mut Frame, app: &TuiApp, area: Rect) {
    if app.repl_active {
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    ":",
                    Style::default()
                        .fg(app.theme.accent)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(&app.repl_input),
                Span::styled("_", Style::default().fg(app.theme.accent)),
            ])),
            area,
        );
        return;
    }
    if app.filter_active {
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    "/",
                    Style::default()
                        .fg(app.theme.accent)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(&app.filter_text),
                Span::styled("_", Style::default().fg(app.theme.accent)),
            ])),
            area,
        );
        return;
    }

    let mut spans = Vec::new();
    if let Some((msg, is_err, _)) = &app.toast {
        spans.push(Span::styled(
            format!(" {msg} "),
            Style::default().fg(if *is_err {
                app.theme.bad
            } else {
                app.theme.good
            }),
        ));
        spans.push(Span::styled(" · ", Style::default().fg(app.theme.ink_muted)));
    }
    spans.push(Span::styled(
        "Ctrl+P palette · : repl · / filter · n new · s submit · w what-if · r refresh · ? help · q quit",
        Style::default().fg(app.theme.ink_muted),
    ));
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}
