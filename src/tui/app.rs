use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use chrono::Local;
use ratatui::layout::Rect;
use tokio::sync::mpsc::UnboundedSender;

use crate::api::types::{
    Assessment, Assignment, FullDataset, PendingMfa, QuizQuestion, QuizSubmissionResult, Rubric,
    RubricScore, SubmissionAnnotation,
};
use crate::config::AppConfig;
use crate::domain::drafts::DraftStore;
use crate::domain::reminders::{CalendarReminder, ReminderStore};
use crate::repl::ReplAction;
use crate::tui::palette::{build_palette_entries, PaletteAction};
use crate::tui::theme::Theme;
use crate::tui::worker::{WorkerCmd, WorkerEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Overview = 0,
    Classes = 1,
    Assignments = 2,
    Grades = 3,
    Calendar = 4,
    Announcements = 5,
    Messages = 6,
    Checkins = 7,
    Portfolio = 8,
    FilesQuizzes = 9,
    Record = 10,
}

impl Tab {
    pub const ALL: [Tab; 11] = [
        Tab::Overview,
        Tab::Classes,
        Tab::Assignments,
        Tab::Grades,
        Tab::Calendar,
        Tab::Announcements,
        Tab::Messages,
        Tab::Checkins,
        Tab::Portfolio,
        Tab::FilesQuizzes,
        Tab::Record,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Overview => "Overview",
            Tab::Classes => "Classes",
            Tab::Assignments => "Assignments",
            Tab::Grades => "Grades",
            Tab::Calendar => "Calendar",
            Tab::Announcements => "News",
            Tab::Messages => "Messages",
            Tab::Checkins => "Check-ins",
            Tab::Portfolio => "Portfolio",
            Tab::FilesQuizzes => "Files & Quiz",
            Tab::Record => "My Record",
        }
    }

    pub fn hotkey(self) -> &'static str {
        match self {
            Tab::Overview => "1",
            Tab::Classes => "2",
            Tab::Assignments => "3",
            Tab::Grades => "4",
            Tab::Calendar => "5",
            Tab::Announcements => "6",
            Tab::Messages => "7",
            Tab::Checkins => "8",
            Tab::Portfolio => "9",
            Tab::FilesQuizzes => "0",
            Tab::Record => "-",
        }
    }

    pub fn from_name(s: &str) -> Option<Tab> {
        match s.trim().to_ascii_lowercase().as_str() {
            "overview" | "home" | "1" => Some(Tab::Overview),
            "classes" | "class" | "2" => Some(Tab::Classes),
            "assignments" | "assign" | "homework" | "3" => Some(Tab::Assignments),
            "grades" | "analytics" | "gpa" | "4" => Some(Tab::Grades),
            "calendar" | "cal" | "5" => Some(Tab::Calendar),
            "announcements" | "news" | "6" => Some(Tab::Announcements),
            "messages" | "msg" | "inbox" | "7" => Some(Tab::Messages),
            "checkins" | "checkin" | "me" | "8" => Some(Tab::Checkins),
            "portfolio" | "9" => Some(Tab::Portfolio),
            "files" | "quizzes" | "quiz" | "0" => Some(Tab::FilesQuizzes),
            "record" | "myrecord" | "-" => Some(Tab::Record),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusPane {
    Sidebar,
    List,
    Detail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalButtonAction {
    Submit,
    Secondary,
    Cancel,
    PickOption(usize),
}

#[derive(Debug, Default, Clone)]
pub struct LayoutRects {
    pub sidebar: Rect,
    pub tab_rects: Vec<(usize, Rect)>,
    pub list: Rect,
    pub list_rows: Vec<(usize, Rect)>,
    pub detail: Rect,
    pub modal: Rect,
    pub modal_buttons: Vec<(ModalButtonAction, Rect)>,
    pub footer: Rect,
}

#[derive(Debug, Clone)]
pub enum ActiveModal {
    Login {
        email: String,
        password: String,
        invisible: bool,
        focus: usize,
        error: Option<String>,
    },
    Mfa {
        pending: PendingMfa,
        code: String,
        error: Option<String>,
    },
    Palette {
        query: String,
        selected: usize,
    },
    TurnIn {
        assignment: Assignment,
        body: String,
        file_path: String,
        focus: usize,
        error: Option<String>,
    },
    Compose {
        recipients: Vec<(String, String)>,
        recipient_idx: usize,
        subject: String,
        body: String,
        notify: bool,
        focus: usize,
        error: Option<String>,
    },
    Checkin {
        mood: i32,
        note: String,
        focus: usize,
    },
    Portfolio {
        title: String,
        link: String,
        description: String,
        focus: usize,
        error: Option<String>,
    },
    Reminder {
        title: String,
        date: String,
        note: String,
        focus: usize,
        error: Option<String>,
    },
    Quiz {
        assessment: Assessment,
        questions: Vec<QuizQuestion>,
        current_q: usize,
        answers: HashMap<String, usize>,
        result: Option<QuizSubmissionResult>,
        loading: bool,
    },
    WhatIf {
        class_id: String,
        class_name: String,
        /// (assignment_id, title, points_possible, override_points)
        items: Vec<(String, String, f64, Option<f64>)>,
        selected: usize,
        input_buf: String,
    },
    Help {
        scroll: u16,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingEditorTarget {
    TurnInBody,
    ComposeBody,
}

#[derive(Debug, Clone)]
pub struct ListRow {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    pub tone: RowTone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowTone {
    Normal,
    Accent,
    Good,
    Warn,
    Bad,
    Muted,
}

pub struct TuiApp {
    pub config: AppConfig,
    pub config_path: PathBuf,
    pub theme: Theme,
    pub backend_name: String,
    pub dataset: Option<FullDataset>,
    pub reminders: Vec<CalendarReminder>,
    pub logged_in: bool,
    pub busy: bool,
    pub spinner_tick: usize,
    pub tab: Tab,
    pub focus: FocusPane,
    pub sidebar_open: bool,
    pub detail_open: bool,
    pub selected_idx: usize,
    pub detail_scroll: u16,
    pub filter_active: bool,
    pub filter_text: String,
    pub repl_active: bool,
    pub repl_input: String,
    pub repl_history: Vec<String>,
    pub repl_history_idx: Option<usize>,
    pub repl_drawer_open: bool,
    pub repl_output: Vec<String>,
    pub modal: Option<ActiveModal>,
    pub palette_recents: Vec<String>,
    pub annotations_cache: HashMap<String, Vec<SubmissionAnnotation>>,
    pub rubric_cache: HashMap<String, (Option<Rubric>, Option<RubricScore>)>,
    pub toast: Option<(String, bool, Instant)>,
    pub rects: LayoutRects,
    pub pending_editor: Option<PendingEditorTarget>,
    pub should_quit: bool,
}

impl TuiApp {
    pub fn new(
        config: AppConfig,
        config_path: PathBuf,
        backend_name: String,
        logged_in: bool,
    ) -> Self {
        let theme = Theme::from_name(&config.ui.theme);
        let tab = Tab::from_name(&config.ui.default_tab).unwrap_or(Tab::Overview);
        let reminders = ReminderStore::default_store().list().unwrap_or_default();
        let modal = if logged_in {
            None
        } else {
            Some(ActiveModal::Login {
                email: String::new(),
                password: String::new(),
                invisible: false,
                focus: 0,
                error: None,
            })
        };

        Self {
            config,
            config_path,
            theme,
            backend_name,
            dataset: None,
            reminders,
            logged_in,
            busy: logged_in,
            spinner_tick: 0,
            tab,
            focus: FocusPane::List,
            sidebar_open: true,
            detail_open: true,
            selected_idx: 0,
            detail_scroll: 0,
            filter_active: false,
            filter_text: String::new(),
            repl_active: false,
            repl_input: String::new(),
            repl_history: Vec::new(),
            repl_history_idx: None,
            repl_drawer_open: false,
            repl_output: Vec::new(),
            modal,
            palette_recents: Vec::new(),
            annotations_cache: HashMap::new(),
            rubric_cache: HashMap::new(),
            toast: None,
            rects: LayoutRects::default(),
            pending_editor: None,
            should_quit: false,
        }
    }

    pub fn set_toast(&mut self, msg: impl Into<String>, is_error: bool) {
        self.toast = Some((msg.into(), is_error, Instant::now()));
    }

    pub fn tick(&mut self) {
        self.spinner_tick = self.spinner_tick.wrapping_add(1);
        if let Some((_, _, at)) = &self.toast {
            if at.elapsed() > Duration::from_secs(5) {
                self.toast = None;
            }
        }
    }

    pub fn spinner_glyph(&self) -> &'static str {
        const FRAMES: [&str; 8] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧"];
        FRAMES[self.spinner_tick % FRAMES.len()]
    }

    pub fn switch_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.selected_idx = 0;
        self.detail_scroll = 0;
    }

    pub fn current_rows(&self) -> Vec<ListRow> {
        let Some(ds) = &self.dataset else {
            return Vec::new();
        };
        let q = self.filter_text.trim().to_ascii_lowercase();
        let matches = |a: &str, b: &str| {
            q.is_empty()
                || a.to_ascii_lowercase().contains(&q)
                || b.to_ascii_lowercase().contains(&q)
        };

        let mut rows = match self.tab {
            Tab::Overview => {
                let today = Local::now().format("%Y-%m-%d").to_string();
                ds.assignments
                    .iter()
                    .filter(|a| {
                        let done = ds.assignment_submissions.iter().any(|s| {
                            s.assignment_id == a.id
                                && matches!(
                                    s.status.as_deref(),
                                    Some("submitted" | "collected" | "returned")
                                )
                        });
                        !done
                            && a.due_date
                                .as_deref()
                                .map(|d| d >= today.as_str())
                                .unwrap_or(true)
                    })
                    .map(|a| ListRow {
                        id: a.id.clone(),
                        title: a.title.clone(),
                        subtitle: ds.class_name(&a.class_id).to_string(),
                        badge: a.due_date.clone().unwrap_or_else(|| "no due".into()),
                        tone: RowTone::Accent,
                    })
                    .collect()
            }
            Tab::Classes => ds
                .classes
                .iter()
                .map(|c| {
                    let st = crate::domain::analytics::class_grade_stats(ds, &c.id);
                    let badge = st
                        .current_pct
                        .map(|p| format!("{p:.1}%"))
                        .unwrap_or_else(|| "—".into());
                    let tone = match st.current_pct {
                        Some(p) if p >= 87.0 => RowTone::Good,
                        Some(p) if p >= 73.0 => RowTone::Warn,
                        Some(_) => RowTone::Bad,
                        None => RowTone::Muted,
                    };
                    ListRow {
                        id: c.id.clone(),
                        title: c.name.clone(),
                        subtitle: c.teacher_name.clone().unwrap_or_default(),
                        badge,
                        tone,
                    }
                })
                .collect(),
            Tab::Assignments => ds
                .assignments
                .iter()
                .map(|a| {
                    let sub = ds
                        .assignment_submissions
                        .iter()
                        .find(|s| s.assignment_id == a.id);
                    let status = sub.and_then(|s| s.status.as_deref()).unwrap_or("todo");
                    let tone = match status {
                        "submitted" | "collected" => RowTone::Good,
                        "returned" => RowTone::Accent,
                        "draft" => RowTone::Warn,
                        _ => RowTone::Normal,
                    };
                    ListRow {
                        id: a.id.clone(),
                        title: a.title.clone(),
                        subtitle: format!(
                            "{} · {}",
                            ds.class_name(&a.class_id),
                            a.due_date.as_deref().unwrap_or("no due")
                        ),
                        badge: status.to_string(),
                        tone,
                    }
                })
                .collect(),
            Tab::Grades => ds
                .grades
                .iter()
                .map(|g| {
                    let title = g
                        .assignments
                        .as_ref()
                        .and_then(|a| a.title.clone())
                        .unwrap_or_else(|| "Assignment".into());
                    let cid = g
                        .assignments
                        .as_ref()
                        .and_then(|a| a.class_id.as_deref())
                        .unwrap_or("");
                    let possible = g.assignments.as_ref().and_then(|a| a.points_possible);
                    let badge = match (g.points_earned, possible) {
                        (Some(e), Some(p)) if p > 0.0 => {
                            format!("{e:.1}/{p:.0} ({:.0}%)", (e / p) * 100.0)
                        }
                        (Some(e), _) => format!("{e:.1}"),
                        (None, _) => g.comment.clone().unwrap_or_else(|| "—".into()),
                    };
                    let tone = match (g.points_earned, possible) {
                        (Some(e), Some(p)) if p > 0.0 && (e / p) * 100.0 >= 87.0 => RowTone::Good,
                        (Some(e), Some(p)) if p > 0.0 && (e / p) * 100.0 >= 73.0 => RowTone::Warn,
                        (Some(_e), Some(p)) if p > 0.0 => RowTone::Bad,
                        _ => RowTone::Muted,
                    };
                    ListRow {
                        id: g.id.clone(),
                        title,
                        subtitle: ds.class_name(cid).to_string(),
                        badge,
                        tone,
                    }
                })
                .collect(),
            Tab::Calendar => {
                let mut out: Vec<ListRow> = ds
                    .calendar
                    .iter()
                    .map(|e| ListRow {
                        id: e.id.clone(),
                        title: e.title.clone(),
                        subtitle: e.location.clone().unwrap_or_else(|| "School".into()),
                        badge: e.event_date.clone(),
                        tone: RowTone::Accent,
                    })
                    .collect();
                for r in &self.reminders {
                    out.push(ListRow {
                        id: r.id.clone(),
                        title: format!("★ {}", r.title),
                        subtitle: r.note.clone().unwrap_or_else(|| "Reminder".into()),
                        badge: r.date.clone(),
                        tone: RowTone::Warn,
                    });
                }
                out.sort_by(|a, b| a.badge.cmp(&b.badge));
                out
            }
            Tab::Announcements => ds
                .announcements
                .iter()
                .map(|a| ListRow {
                    id: a.id.clone(),
                    title: a.title.clone(),
                    subtitle: a.audience.clone().unwrap_or_default(),
                    badge: a.created_at.chars().take(10).collect(),
                    tone: RowTone::Normal,
                })
                .collect(),
            Tab::Messages => {
                let mut seen = HashMap::<String, ListRow>::new();
                let mut order = Vec::new();
                for m in &ds.messages {
                    let pid = if m.sender_id == ds.own_user_id {
                        &m.recipient_id
                    } else {
                        &m.sender_id
                    };
                    let unread = !m.read && m.recipient_id == ds.own_user_id;
                    if let Some(existing) = seen.get_mut(pid) {
                        if unread {
                            existing.tone = RowTone::Warn;
                            existing.badge = "unread".into();
                        }
                    } else {
                        order.push(pid.clone());
                        seen.insert(
                            pid.clone(),
                            ListRow {
                                id: pid.clone(),
                                title: ds.participant_name(pid),
                                subtitle: m
                                    .subject
                                    .clone()
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| m.body.chars().take(48).collect()),
                                badge: if unread {
                                    "unread".into()
                                } else {
                                    m.created_at.chars().take(10).collect()
                                },
                                tone: if unread {
                                    RowTone::Warn
                                } else {
                                    RowTone::Normal
                                },
                            },
                        );
                    }
                }
                order
                    .into_iter()
                    .filter_map(|pid| seen.remove(&pid))
                    .collect()
            }
            Tab::Checkins => ds
                .checkins
                .iter()
                .map(|c| ListRow {
                    id: c.id.clone(),
                    title: format!("Mood {}/5", c.mood),
                    subtitle: c.note.clone().unwrap_or_default(),
                    badge: c.date.clone(),
                    tone: if c.mood >= 4 {
                        RowTone::Good
                    } else if c.mood == 3 {
                        RowTone::Warn
                    } else {
                        RowTone::Bad
                    },
                })
                .collect(),
            Tab::Portfolio => ds
                .portfolio
                .iter()
                .map(|p| ListRow {
                    id: p.id.clone(),
                    title: p.title.clone(),
                    subtitle: p.link.clone().unwrap_or_default(),
                    badge: p.kind.clone().unwrap_or_else(|| "artifact".into()),
                    tone: RowTone::Accent,
                })
                .collect(),
            Tab::FilesQuizzes => {
                let mut out: Vec<ListRow> = ds
                    .assessments
                    .iter()
                    .map(|a| ListRow {
                        id: format!("quiz:{}", a.id),
                        title: format!("[Quiz] {}", a.title),
                        subtitle: ds.class_name(&a.class_id).to_string(),
                        badge: a
                            .due_at
                            .as_deref()
                            .map(|s| s.chars().take(10).collect())
                            .unwrap_or_else(|| "quiz".into()),
                        tone: RowTone::Accent,
                    })
                    .collect();
                for f in &ds.file_uploads {
                    out.push(ListRow {
                        id: format!("file:{}", f.id),
                        title: f.file_name.clone(),
                        subtitle: f
                            .class_id
                            .as_deref()
                            .map(|c| ds.class_name(c))
                            .unwrap_or("School file")
                            .to_string(),
                        badge: f
                            .size_bytes
                            .map(|b| format!("{} KB", b / 1024))
                            .unwrap_or_else(|| "file".into()),
                        tone: RowTone::Normal,
                    });
                }
                out
            }
            Tab::Record => {
                let mut out = Vec::new();
                for b in &ds.behavior_notes {
                    out.push(ListRow {
                        id: format!("beh:{}", b.id),
                        title: b.reason.clone().unwrap_or_else(|| "Behavior note".into()),
                        subtitle: b.notes.clone().unwrap_or_default(),
                        badge: b.date.clone().unwrap_or_else(|| "note".into()),
                        tone: RowTone::Warn,
                    });
                }
                for d in &ds.detentions {
                    out.push(ListRow {
                        id: format!("det:{}", d.id),
                        title: format!("Detention: {}", d.reason.as_deref().unwrap_or("—")),
                        subtitle: d.status.clone().unwrap_or_default(),
                        badge: d.scheduled_date.clone().unwrap_or_default(),
                        tone: RowTone::Bad,
                    });
                }
                for l in ds.login_events.iter().take(20) {
                    out.push(ListRow {
                        id: format!("log:{}", l.id),
                        title: "Sign-in event".into(),
                        subtitle: l.signed_in_at.clone(),
                        badge: l.signed_in_at.chars().take(10).collect(),
                        tone: RowTone::Muted,
                    });
                }
                out
            }
        };

        if !q.is_empty() {
            rows.retain(|r| matches(&r.title, &r.subtitle));
        }
        rows
    }

    pub fn clamp_selection(&mut self) {
        let len = self.current_rows().len();
        if len == 0 {
            self.selected_idx = 0;
        } else if self.selected_idx >= len {
            self.selected_idx = len - 1;
        }
    }

    pub fn move_selection(&mut self, delta: isize) {
        let len = self.current_rows().len();
        if len == 0 {
            self.selected_idx = 0;
            return;
        }
        let next = (self.selected_idx as isize + delta).clamp(0, (len - 1) as isize);
        self.selected_idx = next as usize;
        self.detail_scroll = 0;
    }

    pub fn selected_assignment(&self) -> Option<Assignment> {
        let ds = self.dataset.as_ref()?;
        let row = self.current_rows().get(self.selected_idx)?.clone();
        match self.tab {
            Tab::Overview | Tab::Assignments => {
                ds.assignments.iter().find(|a| a.id == row.id).cloned()
            }
            Tab::Grades => {
                let g = ds.grades.iter().find(|g| g.id == row.id)?;
                ds.assignments
                    .iter()
                    .find(|a| a.id == g.assignment_id)
                    .cloned()
            }
            _ => None,
        }
    }

    pub fn open_turnin_for_selected(&mut self) {
        let Some(a) = self.selected_assignment() else {
            self.set_toast("Select an assignment first", true);
            return;
        };
        let sub = self.dataset.as_ref().and_then(|ds| {
            ds.assignment_submissions
                .iter()
                .find(|s| s.assignment_id == a.id)
        });
        let uid = self
            .dataset
            .as_ref()
            .map(|d| d.own_user_id.as_str())
            .unwrap_or("");
        let saved = DraftStore::default_store().read(uid, &a.id).ok().flatten();
        let body = saved
            .as_ref()
            .map(|d| d.body.clone())
            .or_else(|| sub.and_then(|s| s.body.clone()))
            .unwrap_or_default();
        let file_path = saved.and_then(|d| d.file_path).unwrap_or_default();
        self.modal = Some(ActiveModal::TurnIn {
            assignment: a,
            body,
            file_path,
            focus: 0,
            error: None,
        });
    }

    pub fn open_compose_modal(&mut self, prefill_partner: Option<&str>) {
        let Some(ds) = &self.dataset else {
            self.set_toast("Load data first", true);
            return;
        };
        let mut recipients = vec![(ds.own_user_id.clone(), "Myself".to_string())];
        for c in &ds.message_contacts {
            if !recipients.iter().any(|(id, _)| id == &c.id) {
                let label = match &c.label {
                    Some(l) if !l.is_empty() => format!("{} · {}", c.full_name, l),
                    _ => c.full_name.clone(),
                };
                recipients.push((c.id.clone(), label));
            }
        }
        for c in &ds.classes {
            if let Some(tid) = &c.teacher_id {
                if !recipients.iter().any(|(id, _)| id == tid) {
                    recipients.push((
                        tid.clone(),
                        c.teacher_name.clone().unwrap_or_else(|| tid.clone()),
                    ));
                }
            }
        }
        let idx = prefill_partner
            .and_then(|pid| recipients.iter().position(|(id, _)| id == pid))
            .unwrap_or(0);
        self.modal = Some(ActiveModal::Compose {
            recipients,
            recipient_idx: idx,
            subject: String::new(),
            body: String::new(),
            notify: true,
            focus: 1,
            error: None,
        });
    }

    pub fn open_whatif_for_selected(&mut self) {
        let Some(ds) = &self.dataset else {
            return;
        };
        let class = if self.tab == Tab::Classes {
            self.current_rows()
                .get(self.selected_idx)
                .and_then(|r| ds.classes.iter().find(|c| c.id == r.id))
                .or_else(|| ds.classes.first())
        } else {
            ds.classes.first()
        };
        let Some(c) = class else {
            self.set_toast("No classes loaded", true);
            return;
        };
        let items: Vec<(String, String, f64, Option<f64>)> = ds
            .assignments
            .iter()
            .filter(|a| a.class_id == c.id && a.points_possible.is_some())
            .map(|a| {
                let existing = ds
                    .grades
                    .iter()
                    .find(|g| g.assignment_id == a.id)
                    .and_then(|g| g.points_earned);
                (
                    a.id.clone(),
                    a.title.clone(),
                    a.points_possible.unwrap_or(0.0),
                    existing,
                )
            })
            .collect();
        self.modal = Some(ActiveModal::WhatIf {
            class_id: c.id.clone(),
            class_name: c.name.clone(),
            items,
            selected: 0,
            input_buf: String::new(),
        });
    }

    pub fn open_context_new(&mut self, tx: &UnboundedSender<WorkerCmd>) {
        match self.tab {
            Tab::Messages => self.open_compose_modal(None),
            Tab::Checkins => {
                self.modal = Some(ActiveModal::Checkin {
                    mood: 3,
                    note: String::new(),
                    focus: 0,
                });
            }
            Tab::Portfolio => {
                self.modal = Some(ActiveModal::Portfolio {
                    title: String::new(),
                    link: String::new(),
                    description: String::new(),
                    focus: 0,
                    error: None,
                });
            }
            Tab::Calendar => {
                self.modal = Some(ActiveModal::Reminder {
                    title: String::new(),
                    date: Local::now().format("%Y-%m-%d").to_string(),
                    note: String::new(),
                    focus: 0,
                    error: None,
                });
            }
            Tab::Assignments | Tab::Overview => self.open_turnin_for_selected(),
            Tab::FilesQuizzes => {
                if let Some(row) = self.current_rows().get(self.selected_idx) {
                    if let Some(qid) = row.id.strip_prefix("quiz:") {
                        if let Some(a) = self
                            .dataset
                            .as_ref()
                            .and_then(|d| d.assessments.iter().find(|x| x.id == qid))
                            .cloned()
                        {
                            self.busy = true;
                            self.modal = Some(ActiveModal::Quiz {
                                assessment: a.clone(),
                                questions: Vec::new(),
                                current_q: 0,
                                answers: HashMap::new(),
                                result: None,
                                loading: true,
                            });
                            let _ = tx.send(WorkerCmd::LoadQuiz {
                                assessment_id: a.id,
                            });
                        }
                    }
                }
            }
            _ => self.open_compose_modal(None),
        }
    }

    pub fn execute_palette_selection(&mut self, tx: &UnboundedSender<WorkerCmd>) {
        let Some(ActiveModal::Palette { query, selected }) = &self.modal else {
            return;
        };
        let entries = build_palette_entries(self.dataset.as_ref());
        let matches = crate::tui::palette::search_entries(query, &entries, &self.palette_recents, 10);
        let Some(entry) = matches.get(*selected).copied() else {
            self.modal = None;
            return;
        };
        let id = entry.id.clone();
        let action = entry.action.clone();
        self.palette_recents.retain(|x| x != &id);
        self.palette_recents.insert(0, id);
        self.palette_recents.truncate(12);
        self.modal = None;

        match action {
            PaletteAction::SwitchTab(idx) => {
                if let Some(&t) = Tab::ALL.get(idx) {
                    self.switch_tab(t);
                }
            }
            PaletteAction::Refresh => {
                self.busy = true;
                let _ = tx.send(WorkerCmd::RefreshAll);
            }
            PaletteAction::ToggleSidebar => self.sidebar_open = !self.sidebar_open,
            PaletteAction::OpenCompose => self.open_compose_modal(None),
            PaletteAction::OpenCheckin => {
                self.modal = Some(ActiveModal::Checkin {
                    mood: 3,
                    note: String::new(),
                    focus: 0,
                });
            }
            PaletteAction::OpenPortfolio => {
                self.modal = Some(ActiveModal::Portfolio {
                    title: String::new(),
                    link: String::new(),
                    description: String::new(),
                    focus: 0,
                    error: None,
                });
            }
            PaletteAction::OpenReminder => {
                self.modal = Some(ActiveModal::Reminder {
                    title: String::new(),
                    date: Local::now().format("%Y-%m-%d").to_string(),
                    note: String::new(),
                    focus: 0,
                    error: None,
                });
            }
            PaletteAction::OpenWhatIf => self.open_whatif_for_selected(),
            PaletteAction::OpenTurnInSelected => self.open_turnin_for_selected(),
            PaletteAction::OpenHelp => {
                self.modal = Some(ActiveModal::Help { scroll: 0 });
            }
            PaletteAction::CycleTheme => {
                let next = match self.theme.name {
                    "default" => "paper",
                    "paper" => "mono",
                    _ => "default",
                };
                self.theme = Theme::from_name(next);
                self.config.ui.theme = next.to_string();
                let _ = self.config.save(Some(&self.config_path));
                self.set_toast(format!("Theme: {next}"), false);
            }
            PaletteAction::ToggleScale => {
                use crate::config::GradingScale;
                self.config.ui.grading_scale = match self.config.ui.grading_scale {
                    GradingScale::Standard => GradingScale::Legacy,
                    GradingScale::Legacy => GradingScale::Standard,
                };
                let _ = self.config.save(Some(&self.config_path));
                self.set_toast(
                    format!("Grading scale: {}", self.config.ui.grading_scale.as_str()),
                    false,
                );
            }
            PaletteAction::OpenRepl => {
                self.repl_active = true;
                self.repl_input.clear();
            }
            PaletteAction::Logout => {
                self.busy = true;
                let _ = tx.send(WorkerCmd::Logout { local_only: false });
            }
            PaletteAction::Quit => self.should_quit = true,
            PaletteAction::SelectClass(cid) => {
                self.switch_tab(Tab::Classes);
                self.select_row_by_id(&cid);
            }
            PaletteAction::SelectAssignment(aid) => {
                self.switch_tab(Tab::Assignments);
                self.select_row_by_id(&aid);
            }
            PaletteAction::SelectAnnouncement(aid) => {
                self.switch_tab(Tab::Announcements);
                self.select_row_by_id(&aid);
            }
            PaletteAction::SelectMessagePartner(pid) => {
                self.switch_tab(Tab::Messages);
                self.select_row_by_id(&pid);
            }
            PaletteAction::SelectAssessment(qid) => {
                self.switch_tab(Tab::FilesQuizzes);
                self.select_row_by_id(&format!("quiz:{qid}"));
            }
            PaletteAction::SelectFile(fid) => {
                self.switch_tab(Tab::FilesQuizzes);
                self.select_row_by_id(&format!("file:{fid}"));
            }
        }
    }

    pub fn select_row_by_id(&mut self, id: &str) {
        let rows = self.current_rows();
        if let Some(pos) = rows.iter().position(|r| r.id == id) {
            self.selected_idx = pos;
            self.detail_scroll = 0;
        }
    }

    pub fn handle_worker_event(&mut self, ev: WorkerEvent) {
        match ev {
            WorkerEvent::SnapshotLoaded(ds) => {
                if self.dataset.is_none() {
                    self.dataset = Some(ds);
                    self.clamp_selection();
                }
            }
            WorkerEvent::DatasetUpdated(ds) => {
                self.dataset = Some(ds);
                self.logged_in = true;
                self.clamp_selection();
                self.busy = false;
            }
            WorkerEvent::SignedIn(_) => {
                self.logged_in = true;
                self.modal = None;
                self.set_toast("Signed in", false);
            }
            WorkerEvent::MfaRequired(pending) => {
                self.busy = false;
                self.modal = Some(ActiveModal::Mfa {
                    pending,
                    code: String::new(),
                    error: None,
                });
            }
            WorkerEvent::LoggedOut | WorkerEvent::AuthExpired => {
                self.logged_in = false;
                self.dataset = None;
                self.busy = false;
                self.modal = Some(ActiveModal::Login {
                    email: String::new(),
                    password: String::new(),
                    invisible: false,
                    focus: 0,
                    error: Some("Session ended. Please sign in.".into()),
                });
            }
            WorkerEvent::AnnotationsLoaded {
                submission_id,
                annotations,
            } => {
                self.annotations_cache.insert(submission_id, annotations);
            }
            WorkerEvent::RubricLoaded {
                assignment_id,
                rubric,
                score,
            } => {
                self.rubric_cache.insert(assignment_id, (rubric, score));
            }
            WorkerEvent::QuizLoaded {
                assessment_id,
                questions,
            } => {
                if let Some(ActiveModal::Quiz {
                    assessment,
                    questions: q_slot,
                    loading,
                    ..
                }) = &mut self.modal
                {
                    if assessment.id == assessment_id {
                        *q_slot = questions;
                        *loading = false;
                    }
                }
            }
            WorkerEvent::QuizSubmitted {
                assessment_id,
                result,
            } => {
                if let Some(ActiveModal::Quiz {
                    assessment,
                    result: r_slot,
                    loading,
                    ..
                }) = &mut self.modal
                {
                    if assessment.id == assessment_id {
                        *r_slot = Some(result);
                        *loading = false;
                    }
                }
            }
            WorkerEvent::ReplResult { output, dataset } => {
                if let Some(ds) = dataset {
                    self.dataset = Some(ds);
                }
                if !output.lines.is_empty() {
                    self.repl_output = output.lines;
                    self.repl_drawer_open = true;
                }
                match output.action {
                    ReplAction::GotoTab(name) => {
                        if let Some(t) = Tab::from_name(&name) {
                            self.switch_tab(t);
                        }
                    }
                    ReplAction::SetFilter(f) => {
                        self.filter_text = f;
                        self.clamp_selection();
                    }
                    ReplAction::ClearFilter => {
                        self.filter_text.clear();
                        self.repl_drawer_open = false;
                        self.clamp_selection();
                    }
                    ReplAction::SetTheme(name) => {
                        self.theme = Theme::from_name(&name);
                        self.config.ui.theme = name;
                    }
                    ReplAction::SetScale(scale) => {
                        self.config.ui.grading_scale = scale;
                    }
                    ReplAction::Quit => self.should_quit = true,
                    ReplAction::None | ReplAction::Refresh => {}
                }
            }
            WorkerEvent::Toast { message, is_error } => {
                if is_error {
                    if let Some(ActiveModal::Login { error, .. }) = &mut self.modal {
                        *error = Some(message.clone());
                    } else if let Some(ActiveModal::Mfa { error, .. }) = &mut self.modal {
                        *error = Some(message.clone());
                    }
                }
                self.set_toast(message, is_error);
            }
            WorkerEvent::BusyDone => {
                self.busy = false;
            }
        }
    }
}
