use std::path::PathBuf;

use chrono::Local;
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;
use tokio::sync::mpsc::UnboundedSender;

use crate::repl::commands::complete_command;
use crate::tui::app::{
    ActiveModal, FocusPane, ModalButtonAction, PendingEditorTarget, Tab, TuiApp,
};
use crate::tui::palette::{build_palette_entries, search_entries};
use crate::tui::worker::WorkerCmd;

fn in_rect(r: Rect, col: u16, row: u16) -> bool {
    r.width > 0 && r.height > 0 && col >= r.x && col < r.x + r.width && row >= r.y && row < r.y + r.height
}

pub fn handle_event(app: &mut TuiApp, ev: Event, tx: &UnboundedSender<WorkerCmd>) {
    match ev {
        Event::Key(key) if key.kind == KeyEventKind::Press => handle_key(app, key, tx),
        Event::Mouse(mouse) => handle_mouse(app, mouse, tx),
        _ => {}
    }
}

fn handle_mouse(app: &mut TuiApp, mouse: MouseEvent, tx: &UnboundedSender<WorkerCmd>) {
    let col = mouse.column;
    let row = mouse.row;

    if app.modal.is_some() {
        if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
            for (action, rect) in app.rects.modal_buttons.clone() {
                if in_rect(rect, col, row) {
                    trigger_modal_button(app, action, tx);
                    return;
                }
            }
            if !in_rect(app.rects.modal, col, row)
                && !matches!(app.modal, Some(ActiveModal::Login { .. }))
            {
                app.modal = None;
            }
        }
        return;
    }

    match mouse.kind {
        MouseEventKind::Down(MouseButton::Left) => {
            if in_rect(app.rects.sidebar, col, row) {
                app.focus = FocusPane::Sidebar;
                for (idx, rect) in &app.rects.tab_rects {
                    if in_rect(*rect, col, row) {
                        if let Some(&t) = Tab::ALL.get(*idx) {
                            app.switch_tab(t);
                        }
                        return;
                    }
                }
            } else if in_rect(app.rects.list, col, row) {
                app.focus = FocusPane::List;
                for (idx, rect) in &app.rects.list_rows {
                    if in_rect(*rect, col, row) {
                        if app.selected_idx == *idx {
                            app.focus = FocusPane::Detail;
                            on_item_activated(app, tx);
                        } else {
                            app.selected_idx = *idx;
                            app.detail_scroll = 0;
                            prefetch_detail(app, tx);
                        }
                        return;
                    }
                }
            } else if in_rect(app.rects.detail, col, row) {
                app.focus = FocusPane::Detail;
            }
        }
        MouseEventKind::ScrollUp => {
            if in_rect(app.rects.detail, col, row) {
                app.detail_scroll = app.detail_scroll.saturating_sub(2);
            } else if in_rect(app.rects.list, col, row) {
                app.move_selection(-1);
                prefetch_detail(app, tx);
            }
        }
        MouseEventKind::ScrollDown => {
            if in_rect(app.rects.detail, col, row) {
                app.detail_scroll = app.detail_scroll.saturating_add(2);
            } else if in_rect(app.rects.list, col, row) {
                app.move_selection(1);
                prefetch_detail(app, tx);
            }
        }
        _ => {}
    }
}

fn trigger_modal_button(
    app: &mut TuiApp,
    action: ModalButtonAction,
    tx: &UnboundedSender<WorkerCmd>,
) {
    match action {
        ModalButtonAction::Cancel => {
            if !matches!(app.modal, Some(ActiveModal::Login { .. })) {
                app.modal = None;
            }
        }
        ModalButtonAction::Submit => submit_active_modal(app, true, tx),
        ModalButtonAction::Secondary => submit_active_modal(app, false, tx),
        ModalButtonAction::PickOption(_) => {}
    }
}

fn handle_key(app: &mut TuiApp, key: KeyEvent, tx: &UnboundedSender<WorkerCmd>) {
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        app.should_quit = true;
        return;
    }

    if app.modal.is_some() {
        handle_modal_key(app, key, tx);
        return;
    }

    if app.repl_active {
        handle_repl_bar_key(app, key, tx);
        return;
    }

    if app.filter_active {
        match key.code {
            KeyCode::Esc => {
                app.filter_active = false;
                app.filter_text.clear();
                app.clamp_selection();
            }
            KeyCode::Enter => {
                app.filter_active = false;
            }
            KeyCode::Backspace => {
                app.filter_text.pop();
                app.clamp_selection();
            }
            KeyCode::Char(c) => {
                app.filter_text.push(c);
                app.clamp_selection();
            }
            _ => {}
        }
        return;
    }

    if key.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(key.code, KeyCode::Char('p') | KeyCode::Char('k'))
    {
        app.modal = Some(ActiveModal::Palette {
            query: String::new(),
            selected: 0,
        });
        return;
    }

    match key.code {
        KeyCode::Char('q') => app.should_quit = true,
        KeyCode::Char('?') => app.modal = Some(ActiveModal::Help { scroll: 0 }),
        KeyCode::Char(':') => {
            app.repl_active = true;
            app.repl_input.clear();
            app.repl_history_idx = None;
        }
        KeyCode::Char('/') => {
            app.filter_active = true;
        }
        KeyCode::Char('b') => app.sidebar_open = !app.sidebar_open,
        KeyCode::Char('r') => {
            app.busy = true;
            let _ = tx.send(WorkerCmd::RefreshAll);
        }
        KeyCode::Char('n') => app.open_context_new(tx),
        KeyCode::Char('s') => app.open_turnin_for_selected(),
        KeyCode::Char('w') => app.open_whatif_for_selected(),
        KeyCode::Char('m') => mark_selected_thread_read(app, tx),
        KeyCode::Char('d') => handle_delete_or_download(app, tx),
        KeyCode::Char('j') | KeyCode::Down => {
            if app.focus == FocusPane::Detail {
                app.detail_scroll = app.detail_scroll.saturating_add(1);
            } else {
                app.move_selection(1);
                prefetch_detail(app, tx);
            }
        }
        KeyCode::Char('k') | KeyCode::Up => {
            if app.focus == FocusPane::Detail {
                app.detail_scroll = app.detail_scroll.saturating_sub(1);
            } else {
                app.move_selection(-1);
                prefetch_detail(app, tx);
            }
        }
        KeyCode::Char('g') | KeyCode::Home => {
            app.selected_idx = 0;
            app.detail_scroll = 0;
        }
        KeyCode::Char('G') | KeyCode::End => {
            let len = app.current_rows().len();
            if len > 0 {
                app.selected_idx = len - 1;
            }
            app.detail_scroll = 0;
        }
        KeyCode::PageDown => app.move_selection(10),
        KeyCode::PageUp => app.move_selection(-10),
        KeyCode::Tab => {
            app.focus = match app.focus {
                FocusPane::Sidebar => FocusPane::List,
                FocusPane::List => FocusPane::Detail,
                FocusPane::Detail => FocusPane::Sidebar,
            };
        }
        KeyCode::BackTab => {
            app.focus = match app.focus {
                FocusPane::Sidebar => FocusPane::Detail,
                FocusPane::List => FocusPane::Sidebar,
                FocusPane::Detail => FocusPane::List,
            };
        }
        KeyCode::Enter | KeyCode::Char('l') => {
            app.focus = FocusPane::Detail;
            on_item_activated(app, tx);
        }
        KeyCode::Char('h') | KeyCode::Esc => {
            if app.repl_drawer_open {
                app.repl_drawer_open = false;
            } else if !app.filter_text.is_empty() {
                app.filter_text.clear();
                app.clamp_selection();
            } else if app.focus == FocusPane::Detail {
                app.focus = FocusPane::List;
            }
        }
        KeyCode::Char('[') => {
            let cur = app.tab as usize;
            let prev = if cur == 0 { Tab::ALL.len() - 1 } else { cur - 1 };
            app.switch_tab(Tab::ALL[prev]);
        }
        KeyCode::Char(']') => {
            let next = (app.tab as usize + 1) % Tab::ALL.len();
            app.switch_tab(Tab::ALL[next]);
        }
        KeyCode::Char(c @ '1'..='9') => {
            let idx = (c as usize) - ('1' as usize);
            if let Some(&t) = Tab::ALL.get(idx) {
                app.switch_tab(t);
            }
        }
        KeyCode::Char('0') => app.switch_tab(Tab::FilesQuizzes),
        KeyCode::Char('-') => app.switch_tab(Tab::Record),
        _ => {}
    }
}

fn handle_repl_bar_key(app: &mut TuiApp, key: KeyEvent, tx: &UnboundedSender<WorkerCmd>) {
    match key.code {
        KeyCode::Esc => {
            app.repl_active = false;
        }
        KeyCode::Enter => {
            let line = app.repl_input.trim().to_string();
            app.repl_active = false;
            app.repl_input.clear();
            if !line.is_empty() {
                app.repl_history.push(line.clone());
                app.busy = true;
                let _ = tx.send(WorkerCmd::RunRepl {
                    line,
                    dataset: app.dataset.clone().map(Box::new),
                });
            }
        }
        KeyCode::Tab => {
            let mut extra = Vec::new();
            if let Some(ds) = &app.dataset {
                extra.extend(ds.classes.iter().map(|c| c.name.clone()));
                extra.extend(ds.assignments.iter().map(|a| a.title.clone()));
            }
            let cands = complete_command(&app.repl_input, &extra);
            if let Some(first) = cands.first() {
                if !app.repl_input.contains(' ') {
                    app.repl_input = format!("{first} ");
                }
            }
        }
        KeyCode::Up => {
            if !app.repl_history.is_empty() {
                let next = match app.repl_history_idx {
                    None => app.repl_history.len() - 1,
                    Some(i) => i.saturating_sub(1),
                };
                app.repl_history_idx = Some(next);
                app.repl_input = app.repl_history[next].clone();
            }
        }
        KeyCode::Backspace => {
            app.repl_input.pop();
        }
        KeyCode::Char(c) => app.repl_input.push(c),
        _ => {}
    }
}

fn handle_modal_key(app: &mut TuiApp, key: KeyEvent, tx: &UnboundedSender<WorkerCmd>) {
    let ctrl_e = key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('e');

    match &mut app.modal {
        Some(ActiveModal::Login {
            email,
            password,
            invisible,
            focus,
            ..
        }) => match key.code {
            KeyCode::Esc => app.should_quit = true,
            KeyCode::Tab => *focus = (*focus + 1) % 3,
            KeyCode::BackTab => *focus = (*focus + 2) % 3,
            KeyCode::Enter => submit_active_modal(app, true, tx),
            KeyCode::Char(' ') if *focus == 2 => *invisible = !*invisible,
            KeyCode::Backspace => match *focus {
                0 => {
                    email.pop();
                }
                1 => {
                    password.pop();
                }
                _ => {}
            },
            KeyCode::Char(c) => match *focus {
                0 => email.push(c),
                1 => password.push(c),
                _ => {}
            },
            _ => {}
        },
        Some(ActiveModal::Mfa { code, .. }) => match key.code {
            KeyCode::Esc => {
                app.modal = Some(ActiveModal::Login {
                    email: String::new(),
                    password: String::new(),
                    invisible: false,
                    focus: 0,
                    error: None,
                });
            }
            KeyCode::Enter => submit_active_modal(app, true, tx),
            KeyCode::Backspace => {
                code.pop();
            }
            KeyCode::Char(c) if c.is_ascii_digit() && code.len() < 6 => code.push(c),
            _ => {}
        },
        Some(ActiveModal::Palette { query, selected }) => {
            let entries = build_palette_entries(app.dataset.as_ref());
            let count = search_entries(query, &entries, &app.palette_recents, 12).len();
            match key.code {
                KeyCode::Esc => app.modal = None,
                KeyCode::Down => {
                    if count > 0 {
                        *selected = (*selected + 1) % count;
                    }
                }
                KeyCode::Up => {
                    if count > 0 {
                        *selected = (*selected + count - 1) % count;
                    }
                }
                KeyCode::Enter => app.execute_palette_selection(tx),
                KeyCode::Backspace => {
                    query.pop();
                    *selected = 0;
                }
                KeyCode::Char(c) => {
                    query.push(c);
                    *selected = 0;
                }
                _ => {}
            }
        }
        Some(ActiveModal::TurnIn {
            body,
            file_path,
            focus,
            ..
        }) => {
            if ctrl_e {
                app.pending_editor = Some(PendingEditorTarget::TurnInBody);
                return;
            }
            match key.code {
                KeyCode::Esc => app.modal = None,
                KeyCode::Tab => *focus = (*focus + 1) % 2,
                KeyCode::Enter => submit_active_modal(app, true, tx),
                KeyCode::Backspace => {
                    if *focus == 0 {
                        body.pop();
                    } else {
                        file_path.pop();
                    }
                }
                KeyCode::Char(c) => {
                    if *focus == 0 {
                        body.push(c);
                    } else {
                        file_path.push(c);
                    }
                }
                _ => {}
            }
        }
        Some(ActiveModal::Compose {
            recipients,
            recipient_idx,
            subject,
            body,
            notify,
            focus,
            ..
        }) => {
            if ctrl_e {
                app.pending_editor = Some(PendingEditorTarget::ComposeBody);
                return;
            }
            match key.code {
                KeyCode::Esc => app.modal = None,
                KeyCode::Tab => *focus = (*focus + 1) % 4,
                KeyCode::BackTab => *focus = (*focus + 3) % 4,
                KeyCode::Left if *focus == 0 && !recipients.is_empty() => {
                    *recipient_idx = (*recipient_idx + recipients.len() - 1) % recipients.len();
                }
                KeyCode::Right if *focus == 0 && !recipients.is_empty() => {
                    *recipient_idx = (*recipient_idx + 1) % recipients.len();
                }
                KeyCode::Char(' ') if *focus == 3 => *notify = !*notify,
                KeyCode::Enter => submit_active_modal(app, true, tx),
                KeyCode::Backspace => match *focus {
                    1 => {
                        subject.pop();
                    }
                    2 => {
                        body.pop();
                    }
                    _ => {}
                },
                KeyCode::Char(c) => match *focus {
                    1 => subject.push(c),
                    2 => body.push(c),
                    _ => {}
                },
                _ => {}
            }
        }
        Some(ActiveModal::Checkin { mood, note, focus }) => match key.code {
            KeyCode::Esc => app.modal = None,
            KeyCode::Tab => *focus = (*focus + 1) % 2,
            KeyCode::Left if *focus == 0 => *mood = (*mood - 1).max(1),
            KeyCode::Right if *focus == 0 => *mood = (*mood + 1).min(5),
            KeyCode::Char(c @ '1'..='5') if *focus == 0 => *mood = (c as i32) - ('0' as i32),
            KeyCode::Enter => submit_active_modal(app, true, tx),
            KeyCode::Backspace if *focus == 1 => {
                note.pop();
            }
            KeyCode::Char(c) if *focus == 1 => note.push(c),
            _ => {}
        },
        Some(ActiveModal::Portfolio {
            title,
            link,
            description,
            focus,
            ..
        }) => match key.code {
            KeyCode::Esc => app.modal = None,
            KeyCode::Tab => *focus = (*focus + 1) % 3,
            KeyCode::Enter => submit_active_modal(app, true, tx),
            KeyCode::Backspace => match *focus {
                0 => {
                    title.pop();
                }
                1 => {
                    link.pop();
                }
                _ => {
                    description.pop();
                }
            },
            KeyCode::Char(c) => match *focus {
                0 => title.push(c),
                1 => link.push(c),
                _ => description.push(c),
            },
            _ => {}
        },
        Some(ActiveModal::Reminder {
            title,
            date,
            note,
            focus,
            ..
        }) => match key.code {
            KeyCode::Esc => app.modal = None,
            KeyCode::Tab => *focus = (*focus + 1) % 3,
            KeyCode::Enter => submit_active_modal(app, true, tx),
            KeyCode::Backspace => match *focus {
                0 => {
                    title.pop();
                }
                1 => {
                    date.pop();
                }
                _ => {
                    note.pop();
                }
            },
            KeyCode::Char(c) => match *focus {
                0 => title.push(c),
                1 => date.push(c),
                _ => note.push(c),
            },
            _ => {}
        },
        Some(ActiveModal::Quiz {
            assessment,
            questions,
            current_q,
            answers,
            result,
            loading,
        }) => match key.code {
            KeyCode::Esc => app.modal = None,
            KeyCode::Left if *current_q > 0 => *current_q -= 1,
            KeyCode::Right if *current_q + 1 < questions.len() => *current_q += 1,
            KeyCode::Char(c @ '0'..='9') if !*loading && result.is_none() => {
                let idx = (c as usize) - ('0' as usize);
                if let Some(q) = questions.get(*current_q) {
                    if idx < q.display_options().len() {
                        answers.insert(q.id.clone(), idx);
                    }
                }
            }
            KeyCode::Enter if !*loading && result.is_none() => {
                let pairs: Vec<(String, usize)> =
                    answers.iter().map(|(k, v)| (k.clone(), *v)).collect();
                *loading = true;
                let _ = tx.send(WorkerCmd::SubmitQuiz {
                    assessment_id: assessment.id.clone(),
                    answers: pairs,
                });
            }
            _ => {}
        },
        Some(ActiveModal::WhatIf {
            items,
            selected,
            input_buf,
            ..
        }) => match key.code {
            KeyCode::Esc => app.modal = None,
            KeyCode::Char('j') | KeyCode::Down => {
                if !items.is_empty() {
                    *selected = (*selected + 1) % items.len();
                    input_buf.clear();
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if !items.is_empty() {
                    *selected = (*selected + items.len() - 1) % items.len();
                    input_buf.clear();
                }
            }
            KeyCode::Char(c) if c.is_ascii_digit() || c == '.' => input_buf.push(c),
            KeyCode::Backspace => {
                if input_buf.is_empty() {
                    if let Some(it) = items.get_mut(*selected) {
                        it.3 = None;
                    }
                } else {
                    input_buf.pop();
                }
            }
            KeyCode::Enter => {
                if let (Ok(v), Some(it)) = (input_buf.parse::<f64>(), items.get_mut(*selected)) {
                    it.3 = Some(v);
                }
                input_buf.clear();
            }
            _ => {}
        },
        Some(ActiveModal::Help { scroll }) => match key.code {
            KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') => app.modal = None,
            KeyCode::Char('j') | KeyCode::Down => *scroll = scroll.saturating_add(1),
            KeyCode::Char('k') | KeyCode::Up => *scroll = scroll.saturating_sub(1),
            _ => {}
        },
        None => {}
    }
}

fn submit_active_modal(app: &mut TuiApp, is_primary: bool, tx: &UnboundedSender<WorkerCmd>) {
    let Some(modal) = app.modal.clone() else {
        return;
    };
    match modal {
        ActiveModal::Login {
            email,
            password,
            invisible,
            ..
        } => {
            if email.trim().is_empty() || password.is_empty() {
                if let Some(ActiveModal::Login { error, .. }) = &mut app.modal {
                    *error = Some("Email and password are required.".into());
                }
                return;
            }
            app.busy = true;
            let _ = tx.send(WorkerCmd::Login {
                email,
                password,
                invisible,
            });
        }
        ActiveModal::Mfa { pending, code, .. } => {
            app.busy = true;
            let _ = tx.send(WorkerCmd::VerifyMfa { pending, code });
        }
        ActiveModal::TurnIn {
            assignment,
            body,
            file_path,
            ..
        } => {
            let sid = app
                .dataset
                .as_ref()
                .and_then(|d| d.own_student_id.clone())
                .unwrap_or_default();
            if sid.is_empty() {
                if let Some(ActiveModal::TurnIn { error, .. }) = &mut app.modal {
                    *error = Some("Missing student record.".into());
                }
                return;
            }
            let file = if file_path.trim().is_empty() {
                None
            } else {
                Some(PathBuf::from(file_path.trim()))
            };
            app.busy = true;
            app.modal = None;
            if is_primary {
                let _ = tx.send(WorkerCmd::TurnIn {
                    assignment,
                    student_id: sid,
                    body,
                    file_path: file,
                    is_final: true,
                });
            } else {
                let _ = tx.send(WorkerCmd::SaveDraft {
                    assignment,
                    student_id: sid,
                    body,
                    file_path: file,
                    cloud: true,
                });
            }
        }
        ActiveModal::Compose {
            recipients,
            recipient_idx,
            subject,
            body,
            notify,
            ..
        } => {
            let Some((rid, _)) = recipients.get(recipient_idx) else {
                return;
            };
            if body.trim().is_empty() {
                if let Some(ActiveModal::Compose { error, .. }) = &mut app.modal {
                    *error = Some("Message body cannot be empty.".into());
                }
                return;
            }
            app.busy = true;
            app.modal = None;
            let _ = tx.send(WorkerCmd::SendMessage {
                recipient_id: rid.clone(),
                subject,
                body,
                notify,
            });
        }
        ActiveModal::Checkin { mood, note, .. } => {
            let sid = app
                .dataset
                .as_ref()
                .and_then(|d| d.own_student_id.clone())
                .unwrap_or_default();
            app.busy = true;
            app.modal = None;
            let _ = tx.send(WorkerCmd::CreateCheckin {
                student_id: sid,
                mood,
                note: if note.trim().is_empty() { None } else { Some(note) },
                date: Local::now().format("%Y-%m-%d").to_string(),
            });
        }
        ActiveModal::Portfolio {
            title,
            link,
            description,
            ..
        } => {
            if title.trim().chars().count() < 2 {
                if let Some(ActiveModal::Portfolio { error, .. }) = &mut app.modal {
                    *error = Some("Title must be at least 2 characters.".into());
                }
                return;
            }
            let sid = app
                .dataset
                .as_ref()
                .and_then(|d| d.own_student_id.clone())
                .unwrap_or_default();
            app.busy = true;
            app.modal = None;
            let _ = tx.send(WorkerCmd::AddPortfolio {
                student_id: sid,
                title,
                description: if description.trim().is_empty() {
                    None
                } else {
                    Some(description)
                },
                link: if link.trim().is_empty() {
                    None
                } else {
                    Some(link)
                },
            });
        }
        ActiveModal::Reminder {
            title, date, note, ..
        } => {
            if title.trim().is_empty() || date.trim().is_empty() {
                if let Some(ActiveModal::Reminder { error, .. }) = &mut app.modal {
                    *error = Some("Title and YYYY-MM-DD date required.".into());
                }
                return;
            }
            if let Ok(item) = crate::domain::reminders::ReminderStore::default_store().add(
                &title,
                &date,
                if note.trim().is_empty() {
                    None
                } else {
                    Some(note.as_str())
                },
            ) {
                app.reminders.push(item);
                app.set_toast("Reminder saved", false);
            }
            app.modal = None;
        }
        _ => {}
    }
}

fn prefetch_detail(app: &TuiApp, tx: &UnboundedSender<WorkerCmd>) {
    let Some(ds) = &app.dataset else {
        return;
    };
    if matches!(app.tab, Tab::Assignments | Tab::Overview) {
        if let Some(a) = app.selected_assignment() {
            if let Some(sub) = ds
                .assignment_submissions
                .iter()
                .find(|s| s.assignment_id == a.id)
            {
                if !app.annotations_cache.contains_key(&sub.id) {
                    let _ = tx.send(WorkerCmd::LoadAnnotations {
                        submission_id: sub.id.clone(),
                    });
                }
            }
            if let Some(rid) = &a.rubric_id {
                if !app.rubric_cache.contains_key(&a.id) {
                    let _ = tx.send(WorkerCmd::LoadRubric {
                        rubric_id: rid.clone(),
                        assignment_id: a.id,
                    });
                }
            }
        }
    }
}

fn on_item_activated(app: &mut TuiApp, tx: &UnboundedSender<WorkerCmd>) {
    prefetch_detail(app, tx);
    if app.tab == Tab::Messages {
        mark_selected_thread_read(app, tx);
    } else if app.tab == Tab::FilesQuizzes {
        if let Some(row) = app.current_rows().get(app.selected_idx) {
            if row.id.starts_with("quiz:") {
                app.open_context_new(tx);
            }
        }
    }
}

fn mark_selected_thread_read(app: &mut TuiApp, tx: &UnboundedSender<WorkerCmd>) {
    if app.tab != Tab::Messages {
        return;
    }
    let Some(ds) = &app.dataset else {
        return;
    };
    let rows = app.current_rows();
    let Some(row) = rows.get(app.selected_idx) else {
        return;
    };
    let ids: Vec<String> = ds
        .messages
        .iter()
        .filter(|m| !m.read && m.recipient_id == ds.own_user_id && m.sender_id == row.id)
        .map(|m| m.id.clone())
        .collect();
    if !ids.is_empty() {
        let _ = tx.send(WorkerCmd::MarkRead { message_ids: ids });
    }
}

fn handle_delete_or_download(app: &mut TuiApp, tx: &UnboundedSender<WorkerCmd>) {
    let rows = app.current_rows();
    let Some(row) = rows.get(app.selected_idx) else {
        return;
    };
    if app.tab == Tab::Portfolio {
        app.busy = true;
        let _ = tx.send(WorkerCmd::DeletePortfolio { id: row.id.clone() });
    } else if app.tab == Tab::FilesQuizzes {
        if let Some(fid) = row.id.strip_prefix("file:") {
            if let Some(f) = app
                .dataset
                .as_ref()
                .and_then(|d| d.file_uploads.iter().find(|x| x.id == fid))
            {
                app.busy = true;
                let _ = tx.send(WorkerCmd::DownloadFile {
                    storage_path: f.storage_path.clone(),
                    dest: PathBuf::from(&f.file_name),
                });
            }
        }
    }
}
