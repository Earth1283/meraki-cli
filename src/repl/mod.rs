pub mod commands;

use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use chrono::Local;

use crate::api::types::FullDataset;
use crate::api::MerakiClient;
use crate::cli::output::{
    resolve_assignment, resolve_class, resolve_file, resolve_portfolio, resolve_recipient_id,
    short_id, CliStyle,
};
use crate::config::{AppConfig, GradingScale};
use crate::domain::analytics::class_grade_stats_with_whatif;
use crate::domain::drafts::DraftStore;
use crate::domain::grading::{letter_grade, overall_grade};
use crate::domain::reminders::ReminderStore;
use crate::domain::snapshot::SnapshotStore;
use crate::error::{MerakiError, Result};
use crate::repl::commands::REPL_COMMANDS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplAction {
    None,
    Refresh,
    GotoTab(String),
    SetFilter(String),
    ClearFilter,
    SetTheme(String),
    SetScale(GradingScale),
    Quit,
}

#[derive(Debug, Clone)]
pub struct ReplOutput {
    pub lines: Vec<String>,
    pub action: ReplAction,
    pub mutated: bool,
}

impl ReplOutput {
    pub fn text(lines: Vec<String>) -> Self {
        Self {
            lines,
            action: ReplAction::None,
            mutated: false,
        }
    }

    pub fn with_action(lines: Vec<String>, action: ReplAction, mutated: bool) -> Self {
        Self {
            lines,
            action,
            mutated,
        }
    }
}

pub struct ReplContext<'a> {
    pub client: &'a MerakiClient,
    pub config: &'a mut AppConfig,
    pub config_path: &'a Path,
    pub dataset: &'a mut Option<FullDataset>,
}

impl<'a> ReplContext<'a> {
    async fn ensure_dataset(&mut self) -> Result<&FullDataset> {
        if self.dataset.is_none() {
            let ds = self.client.fetch_full_dataset().await?;
            let _ = SnapshotStore::default_store().save(&ds.own_user_id, &ds);
            *self.dataset = Some(ds);
        }
        Ok(self.dataset.as_ref().expect("dataset loaded"))
    }
}

pub fn parse_tokens(line: &str) -> Result<Vec<String>> {
    shell_words::split(line.trim())
        .map_err(|e| MerakiError::Validation(format!("unclosed quote in command: {e}")))
}

pub async fn eval_repl_line(ctx: &mut ReplContext<'_>, line: &str) -> Result<ReplOutput> {
    let tokens = parse_tokens(line)?;
    if tokens.is_empty() {
        return Ok(ReplOutput::text(Vec::new()));
    }
    let cmd = tokens[0].to_ascii_lowercase();
    let args = &tokens[1..];

    match cmd.as_str() {
        "q" | "quit" | "exit" => Ok(ReplOutput::with_action(
            vec!["Goodbye.".to_string()],
            ReplAction::Quit,
            false,
        )),
        "help" | "?" => {
            let mut lines = vec!["Available commands:".to_string()];
            for (syntax, desc) in REPL_COMMANDS {
                lines.push(format!("  {syntax:<52} {desc}"));
            }
            Ok(ReplOutput::text(lines))
        }
        "refresh" => {
            let ds = ctx.client.fetch_full_dataset().await?;
            let _ = SnapshotStore::default_store().save(&ds.own_user_id, &ds);
            let n_assign = ds.assignments.len();
            let n_classes = ds.classes.len();
            *ctx.dataset = Some(ds);
            Ok(ReplOutput::with_action(
                vec![format!(
                    "Refreshed ({n_classes} classes, {n_assign} assignments)."
                )],
                ReplAction::Refresh,
                false,
            ))
        }
        "goto" | "tab" => {
            let target = args.first().ok_or_else(|| {
                MerakiError::Validation("usage: goto <tab>".to_string())
            })?;
            Ok(ReplOutput::with_action(
                vec![format!("Switched to tab '{target}'")],
                ReplAction::GotoTab(target.to_ascii_lowercase()),
                false,
            ))
        }
        "filter" => {
            let text = args.join(" ");
            Ok(ReplOutput::with_action(
                vec![format!("Filter: '{text}'")],
                ReplAction::SetFilter(text),
                false,
            ))
        }
        "clear" => Ok(ReplOutput::with_action(
            vec!["Cleared filter.".to_string()],
            ReplAction::ClearFilter,
            false,
        )),
        "theme" => {
            let name = args.first().ok_or_else(|| {
                MerakiError::Validation("usage: theme <default|paper|mono>".to_string())
            })?;
            let normalized = name.to_ascii_lowercase();
            if !matches!(normalized.as_str(), "default" | "linear" | "paper" | "mono") {
                return Err(MerakiError::Validation(
                    "unknown theme (expected: default, paper, mono)".into(),
                ));
            }
            ctx.config.ui.theme = normalized.clone();
            let _ = ctx.config.save(Some(ctx.config_path));
            Ok(ReplOutput::with_action(
                vec![format!("Theme set to '{normalized}'")],
                ReplAction::SetTheme(normalized),
                false,
            ))
        }
        "scale" => {
            let raw = args.first().ok_or_else(|| {
                MerakiError::Validation("usage: scale <standard|legacy>".to_string())
            })?;
            let scale = GradingScale::from_str(raw)?;
            ctx.config.ui.grading_scale = scale;
            let _ = ctx.config.save(Some(ctx.config_path));
            Ok(ReplOutput::with_action(
                vec![format!("Grading scale set to '{}'", scale.as_str())],
                ReplAction::SetScale(scale),
                false,
            ))
        }
        "overview" => {
            let scale = ctx.config.ui.grading_scale;
            let ds = ctx.ensure_dataset().await?;
            let overall = overall_grade(ds, scale);
            let mut lines = vec![format!(
                "Student: {} | Classes: {} | Unread: {}",
                if ds.own_student_name.is_empty() {
                    "Unknown"
                } else {
                    &ds.own_student_name
                },
                ds.classes.len(),
                ds.unread_count()
            )];
            if let Some(o) = overall {
                lines.push(format!(
                    "Overall: {:.1}% ({}) | GPA: {}",
                    o.pct,
                    o.letter,
                    o.gpa.map(|g| format!("{g:.2}")).unwrap_or_else(|| "—".into())
                ));
            }
            Ok(ReplOutput::text(lines))
        }
        "classes" => {
            let scale = ctx.config.ui.grading_scale;
            let ds = ctx.ensure_dataset().await?;
            let mut lines = Vec::new();
            for c in &ds.classes {
                let st = class_grade_stats_with_whatif(ds, &c.id, None, None);
                let g = st
                    .current_pct
                    .map(|p| {
                        let l = letter_grade(Some(p), scale).map(|x| x.letter).unwrap_or("");
                        format!("{p:.1}% {l}")
                    })
                    .unwrap_or_else(|| "—".into());
                lines.push(format!(
                    "P{} {} ({}) — {} [{}]",
                    c.period.map(|p| p.to_string()).unwrap_or_else(|| "-".into()),
                    c.name,
                    c.teacher_name.as_deref().unwrap_or("—"),
                    g,
                    short_id(&c.id)
                ));
            }
            if lines.is_empty() {
                lines.push("No classes found.".into());
            }
            Ok(ReplOutput::text(lines))
        }
        "assignments" => {
            let ds = ctx.ensure_dataset().await?;
            let class_filter = if let Some(q) = args.first() {
                Some(resolve_class(ds, q)?.id.clone())
            } else {
                None
            };
            let mut lines = Vec::new();
            for a in &ds.assignments {
                if let Some(ref cid) = class_filter {
                    if &a.class_id != cid {
                        continue;
                    }
                }
                let status = ds
                    .assignment_submissions
                    .iter()
                    .find(|s| s.assignment_id == a.id)
                    .and_then(|s| s.status.as_deref())
                    .unwrap_or("not started");
                lines.push(format!(
                    "{} | {} | {} [{}] ({})",
                    a.due_date.as_deref().unwrap_or("no due"),
                    ds.class_name(&a.class_id),
                    a.title,
                    status,
                    short_id(&a.id)
                ));
            }
            if lines.is_empty() {
                lines.push("No assignments match.".into());
            }
            Ok(ReplOutput::text(lines))
        }
        "submit" => {
            if args.is_empty() {
                return Err(MerakiError::Validation(
                    "usage: submit <assignment> --body <text> [--file <path>] [--draft]".into(),
                ));
            }
            let assign_q = &args[0];
            let mut body = String::new();
            let mut file: Option<PathBuf> = None;
            let mut is_final = true;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--body" => {
                        i += 1;
                        body = args.get(i).cloned().unwrap_or_default();
                    }
                    "--file" => {
                        i += 1;
                        if let Some(p) = args.get(i) {
                            file = Some(PathBuf::from(p));
                        }
                    }
                    "--draft" => is_final = false,
                    other if body.is_empty() => body = other.to_string(),
                    other => {
                        body.push(' ');
                        body.push_str(other);
                    }
                }
                i += 1;
            }
            let ds = ctx.ensure_dataset().await?.clone();
            let a = resolve_assignment(&ds, assign_q)?;
            let sid = ds
                .own_student_id
                .as_deref()
                .ok_or_else(|| MerakiError::Validation("No student record found.".into()))?;
            let sub_id = ctx
                .client
                .turn_in_assignment(a, sid, &body, file.as_deref(), is_final)
                .await?;
            let _ = DraftStore::default_store().remove(&ds.own_user_id, &a.id);
            Ok(ReplOutput::with_action(
                vec![format!(
                    "{} '{}' ({})",
                    if is_final { "Turned in" } else { "Saved draft for" },
                    a.title,
                    short_id(&sub_id)
                )],
                ReplAction::Refresh,
                true,
            ))
        }
        "draft" => {
            let sub = args.first().map(|s| s.to_ascii_lowercase());
            let ds = ctx.ensure_dataset().await?.clone();
            let store = DraftStore::default_store();
            match sub.as_deref() {
                Some("list") | None => {
                    let items = store.list(&ds.own_user_id)?;
                    let lines = if items.is_empty() {
                        vec!["No local drafts.".into()]
                    } else {
                        items
                            .into_iter()
                            .map(|d| format!("{} ({} chars)", short_id(&d.assignment_id), d.body.len()))
                            .collect()
                    };
                    Ok(ReplOutput::text(lines))
                }
                Some("save") => {
                    let assign_q = args.get(1).ok_or_else(|| {
                        MerakiError::Validation(
                            "usage: draft save <assignment> --body <text> [--cloud]".into(),
                        )
                    })?;
                    let a = resolve_assignment(&ds, assign_q)?;
                    let mut body = String::new();
                    let mut cloud = false;
                    let mut i = 2;
                    while i < args.len() {
                        match args[i].as_str() {
                            "--body" => {
                                i += 1;
                                body = args.get(i).cloned().unwrap_or_default();
                            }
                            "--cloud" => cloud = true,
                            other => {
                                if !body.is_empty() {
                                    body.push(' ');
                                }
                                body.push_str(other);
                            }
                        }
                        i += 1;
                    }
                    if cloud {
                        let sid = ds.own_student_id.as_deref().ok_or_else(|| {
                            MerakiError::Validation("No student record found.".into())
                        })?;
                        ctx.client.save_cloud_draft(a, sid, &body, None).await?;
                    }
                    store.save_text(
                        &ds.own_user_id,
                        &a.id,
                        body,
                        None,
                        !cloud,
                        if cloud { Some(chrono::Utc::now().timestamp()) } else { None },
                    )?;
                    Ok(ReplOutput::with_action(
                        vec![format!("Saved draft for '{}'", a.title)],
                        if cloud { ReplAction::Refresh } else { ReplAction::None },
                        cloud,
                    ))
                }
                Some("discard") => {
                    let assign_q = args.get(1).ok_or_else(|| {
                        MerakiError::Validation("usage: draft discard <assignment>".into())
                    })?;
                    let a = resolve_assignment(&ds, assign_q)?;
                    let ok = store.remove(&ds.own_user_id, &a.id)?;
                    Ok(ReplOutput::text(vec![if ok {
                        format!("Discarded local draft for '{}'", a.title)
                    } else {
                        "No local draft found.".into()
                    }]))
                }
                Some(other) => Err(MerakiError::Validation(format!(
                    "unknown draft subcommand '{other}'"
                ))),
            }
        }
        "grades" => {
            let ds = ctx.ensure_dataset().await?;
            let class_filter = if let Some(q) = args.first() {
                Some(resolve_class(ds, q)?.id.clone())
            } else {
                None
            };
            let mut lines = Vec::new();
            for g in &ds.grades {
                let cid = g.assignments.as_ref().and_then(|a| a.class_id.as_deref());
                if let Some(ref want) = class_filter {
                    if cid != Some(want.as_str()) {
                        continue;
                    }
                }
                let title = g
                    .assignments
                    .as_ref()
                    .and_then(|a| a.title.as_deref())
                    .unwrap_or("Assignment");
                let possible = g.assignments.as_ref().and_then(|a| a.points_possible);
                let score = match (g.points_earned, possible) {
                    (Some(e), Some(p)) => format!("{e:.1}/{p:.1}"),
                    (Some(e), None) => format!("{e:.1}"),
                    (None, _) => g.comment.clone().unwrap_or_else(|| "—".into()),
                };
                lines.push(format!(
                    "{} — {}: {score}",
                    cid.map(|id| ds.class_name(id)).unwrap_or("—"),
                    title
                ));
            }
            if lines.is_empty() {
                lines.push("No grades found.".into());
            }
            Ok(ReplOutput::text(lines))
        }
        "gpa" => {
            let scale = match args.first() {
                Some(s) => GradingScale::from_str(s)?,
                None => ctx.config.ui.grading_scale,
            };
            let ds = ctx.ensure_dataset().await?;
            match overall_grade(ds, scale) {
                Some(o) => Ok(ReplOutput::text(vec![format!(
                    "Overall ({}) : {:.1}% ({}) | GPA: {}",
                    o.scale.as_str(),
                    o.pct,
                    o.letter,
                    o.gpa.map(|g| format!("{g:.3}")).unwrap_or_else(|| "—".into())
                )])),
                None => Ok(ReplOutput::text(vec!["No graded work yet.".into()])),
            }
        }
        "whatif" => {
            if args.len() < 2 {
                return Err(MerakiError::Validation(
                    "usage: whatif <class> <assignment>=<points>...".into(),
                ));
            }
            let ds = ctx.ensure_dataset().await?;
            let c = resolve_class(ds, &args[0])?;
            let mut map = HashMap::new();
            for spec in &args[1..] {
                let (aq, ps) = spec.split_once('=').ok_or_else(|| {
                    MerakiError::Validation(format!("expected ASSIGNMENT=POINTS, got '{spec}'"))
                })?;
                let pts: f64 = ps.trim().parse().map_err(|_| {
                    MerakiError::Validation(format!("invalid points '{ps}'"))
                })?;
                let assign = ds
                    .assignments
                    .iter()
                    .filter(|a| a.class_id == c.id)
                    .find(|a| {
                        a.id == aq.trim()
                            || a.title
                                .to_ascii_lowercase()
                                .contains(&aq.trim().to_ascii_lowercase())
                    })
                    .ok_or_else(|| {
                        MerakiError::Validation(format!("no assignment '{aq}' in {}", c.name))
                    })?;
                map.insert(assign.id.clone(), pts);
            }
            let before = class_grade_stats_with_whatif(ds, &c.id, None, None);
            let after = class_grade_stats_with_whatif(ds, &c.id, Some(&map), None);
            Ok(ReplOutput::text(vec![format!(
                "{}: {} -> {}",
                c.name,
                before
                    .current_pct
                    .map(|p| format!("{p:.1}%"))
                    .unwrap_or_else(|| "—".into()),
                after
                    .current_pct
                    .map(|p| format!("{p:.1}%"))
                    .unwrap_or_else(|| "—".into())
            )]))
        }
        "msg" | "messages" => {
            let sub = args.first().map(|s| s.to_ascii_lowercase());
            let ds = ctx.ensure_dataset().await?.clone();
            match sub.as_deref() {
                Some("list") | None => {
                    let lines: Vec<String> = ds
                        .messages
                        .iter()
                        .take(20)
                        .map(|m| {
                            format!(
                                "{} {} -> {}: {} ({})",
                                if m.read { " " } else { "*" },
                                ds.participant_name(&m.sender_id),
                                ds.participant_name(&m.recipient_id),
                                m.subject.as_deref().unwrap_or("(no subject)"),
                                short_id(&m.id)
                            )
                        })
                        .collect();
                    Ok(ReplOutput::text(if lines.is_empty() {
                        vec!["No messages.".into()]
                    } else {
                        lines
                    }))
                }
                Some("send") => {
                    if args.len() < 4 {
                        return Err(MerakiError::Validation(
                            "usage: msg send <to> <subject> <body>".into(),
                        ));
                    }
                    let (rid, rname) = resolve_recipient_id(&ds, &args[1])?;
                    let subject = &args[2];
                    let body = args[3..].join(" ");
                    let (id, _) = ctx.client.send_message(&rid, subject, &body, true).await?;
                    Ok(ReplOutput::with_action(
                        vec![format!("Sent message to {rname} ({})", short_id(&id))],
                        ReplAction::Refresh,
                        true,
                    ))
                }
                Some("read") => {
                    let target = args.get(1).ok_or_else(|| {
                        MerakiError::Validation("usage: msg read <id_or_partner>".into())
                    })?;
                    if let Some(m) = ds
                        .messages
                        .iter()
                        .find(|m| m.id == *target || m.id.starts_with(target))
                    {
                        ctx.client.mark_message_read(&m.id).await?;
                        Ok(ReplOutput::with_action(
                            vec![format!("Marked {} read", short_id(&m.id))],
                            ReplAction::Refresh,
                            true,
                        ))
                    } else {
                        let (pid, pname) = resolve_recipient_id(&ds, target)?;
                        let unread: Vec<_> = ds
                            .messages
                            .iter()
                            .filter(|m| {
                                !m.read && m.recipient_id == ds.own_user_id && m.sender_id == pid
                            })
                            .collect();
                        for m in &unread {
                            ctx.client.mark_message_read(&m.id).await?;
                        }
                        Ok(ReplOutput::with_action(
                            vec![format!("Marked {} message(s) from {pname} read", unread.len())],
                            ReplAction::Refresh,
                            true,
                        ))
                    }
                }
                Some(other) => Err(MerakiError::Validation(format!(
                    "unknown msg subcommand '{other}'"
                ))),
            }
        }
        "checkin" => {
            let mood_raw = args.first().ok_or_else(|| {
                MerakiError::Validation("usage: checkin <1-5> [note]".into())
            })?;
            let mood: i32 = mood_raw
                .parse()
                .map_err(|_| MerakiError::Validation("mood must be 1..5".into()))?;
            let note = if args.len() > 1 {
                Some(args[1..].join(" "))
            } else {
                None
            };
            let ds = ctx.ensure_dataset().await?.clone();
            let sid = ds
                .own_student_id
                .as_deref()
                .ok_or_else(|| MerakiError::Validation("No student record found.".into()))?;
            let today = Local::now().format("%Y-%m-%d").to_string();
            ctx.client
                .create_checkin(sid, mood, note.as_deref(), &today)
                .await?;
            Ok(ReplOutput::with_action(
                vec![format!("Checked in (mood {mood}/5 on {today})")],
                ReplAction::Refresh,
                true,
            ))
        }
        "portfolio" => {
            let sub = args.first().map(|s| s.to_ascii_lowercase());
            let ds = ctx.ensure_dataset().await?.clone();
            match sub.as_deref() {
                Some("list") | None => {
                    let lines: Vec<String> = ds
                        .portfolio
                        .iter()
                        .map(|p| format!("{} ({})", p.title, short_id(&p.id)))
                        .collect();
                    Ok(ReplOutput::text(if lines.is_empty() {
                        vec!["Portfolio is empty.".into()]
                    } else {
                        lines
                    }))
                }
                Some("add") => {
                    let title = args.get(1).ok_or_else(|| {
                        MerakiError::Validation("usage: portfolio add <title> [link] [desc]".into())
                    })?;
                    let link = args.get(2).map(String::as_str);
                    let desc = if args.len() > 3 {
                        Some(args[3..].join(" "))
                    } else {
                        None
                    };
                    let sid = ds.own_student_id.as_deref().ok_or_else(|| {
                        MerakiError::Validation("No student record found.".into())
                    })?;
                    let id = ctx
                        .client
                        .add_portfolio_item(sid, title, desc.as_deref(), link)
                        .await?;
                    Ok(ReplOutput::with_action(
                        vec![format!("Added portfolio item '{title}' ({})", short_id(&id))],
                        ReplAction::Refresh,
                        true,
                    ))
                }
                Some("rm") | Some("del") => {
                    let q = args.get(1).ok_or_else(|| {
                        MerakiError::Validation("usage: portfolio rm <id_or_title>".into())
                    })?;
                    let item = resolve_portfolio(&ds, q)?;
                    ctx.client.delete_portfolio_item(&item.id).await?;
                    Ok(ReplOutput::with_action(
                        vec![format!("Removed '{}'", item.title)],
                        ReplAction::Refresh,
                        true,
                    ))
                }
                Some(other) => Err(MerakiError::Validation(format!(
                    "unknown portfolio subcommand '{other}'"
                ))),
            }
        }
        "reminder" | "reminders" => {
            let store = ReminderStore::default_store();
            let sub = args.first().map(|s| s.to_ascii_lowercase());
            match sub.as_deref() {
                Some("list") | None => {
                    let items = store.list()?;
                    let lines: Vec<String> = items
                        .into_iter()
                        .map(|r| format!("{} | {} ({})", r.date, r.title, short_id(&r.id)))
                        .collect();
                    Ok(ReplOutput::text(if lines.is_empty() {
                        vec!["No local reminders.".into()]
                    } else {
                        lines
                    }))
                }
                Some("add") => {
                    if args.len() < 3 {
                        return Err(MerakiError::Validation(
                            "usage: reminder add <YYYY-MM-DD> <title> [note]".into(),
                        ));
                    }
                    let date = &args[1];
                    let title = &args[2];
                    let note = if args.len() > 3 {
                        Some(args[3..].join(" "))
                    } else {
                        None
                    };
                    let item = store.add(title, date, note.as_deref())?;
                    Ok(ReplOutput::text(vec![format!(
                        "Added reminder '{}' on {} ({})",
                        item.title,
                        item.date,
                        short_id(&item.id)
                    )]))
                }
                Some("rm") => {
                    let id = args.get(1).ok_or_else(|| {
                        MerakiError::Validation("usage: reminder rm <id>".into())
                    })?;
                    if store.remove(id)? {
                        Ok(ReplOutput::text(vec!["Removed reminder.".into()]))
                    } else {
                        Err(MerakiError::Validation(format!("no reminder '{id}'")))
                    }
                }
                Some(other) => Err(MerakiError::Validation(format!(
                    "unknown reminder subcommand '{other}'"
                ))),
            }
        }
        "files" => {
            let ds = ctx.ensure_dataset().await?;
            let class_filter = if let Some(q) = args.first() {
                Some(resolve_class(ds, q)?.id.clone())
            } else {
                None
            };
            let lines: Vec<String> = ds
                .file_uploads
                .iter()
                .filter(|f| {
                    class_filter
                        .as_ref()
                        .map(|cid| f.class_id.as_deref() == Some(cid.as_str()))
                        .unwrap_or(true)
                })
                .map(|f| format!("{} ({})", f.file_name, short_id(&f.id)))
                .collect();
            Ok(ReplOutput::text(if lines.is_empty() {
                vec!["No files.".into()]
            } else {
                lines
            }))
        }
        "download" => {
            let q = args.first().ok_or_else(|| {
                MerakiError::Validation("usage: download <file> [out_path]".into())
            })?;
            let ds = ctx.ensure_dataset().await?.clone();
            let f = resolve_file(&ds, q)?;
            let dest = args
                .get(1)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(&f.file_name));
            let bytes = ctx.client.download_file(&f.storage_path, &dest).await?;
            Ok(ReplOutput::text(vec![format!(
                "Downloaded {} ({bytes} bytes) -> {}",
                f.file_name,
                dest.display()
            )]))
        }
        "config" => {
            let sub = args.first().map(|s| s.to_ascii_lowercase());
            match sub.as_deref() {
                Some("get") => {
                    let k = args.get(1).ok_or_else(|| {
                        MerakiError::Validation("usage: config get <key>".into())
                    })?;
                    Ok(ReplOutput::text(vec![ctx.config.get_key(k)?]))
                }
                Some("set") => {
                    if args.len() < 3 {
                        return Err(MerakiError::Validation(
                            "usage: config set <key> <value>".into(),
                        ));
                    }
                    ctx.config.set_key(&args[1], &args[2])?;
                    ctx.config.save(Some(ctx.config_path))?;
                    Ok(ReplOutput::text(vec![format!("Set {} = {}", args[1], args[2])]))
                }
                _ => Ok(ReplOutput::text(vec![format!(
                    "auth.backend={} | ui.theme={} | ui.grading_scale={}",
                    ctx.config.auth.backend,
                    ctx.config.ui.theme,
                    ctx.config.ui.grading_scale.as_str()
                )])),
            }
        }
        "auth" => {
            let sub = args.first().map(|s| s.to_ascii_lowercase());
            match sub.as_deref() {
                Some("logout") => {
                    ctx.client.sign_out(false).await?;
                    *ctx.dataset = None;
                    Ok(ReplOutput::text(vec!["Signed out.".into()]))
                }
                _ => {
                    let s = ctx.client.get_session();
                    Ok(ReplOutput::text(vec![match s {
                        Some(s) => format!(
                            "Signed in as {} via {}",
                            s.email,
                            ctx.client.store().backend_name()
                        ),
                        None => format!(
                            "Not signed in (backend: {})",
                            ctx.client.store().backend_name()
                        ),
                    }]))
                }
            }
        }
        other => Err(MerakiError::Validation(format!(
            "unknown command '{other}' (type `help` for commands)"
        ))),
    }
}

pub async fn run_standalone_repl(
    client: MerakiClient,
    mut config: AppConfig,
    config_path: PathBuf,
    style: CliStyle,
) -> Result<()> {
    println!(
        "{} {}",
        style.accent("meraki repl"),
        style.dim("— type `help` for commands, `quit` to exit")
    );
    let mut dataset = if let Some(s) = client.get_session() {
        SnapshotStore::default_store()
            .load(&s.user_id)
            .ok()
            .flatten()
    } else {
        None
    };

    let stdin = io::stdin();
    let mut lines = stdin.lock().lines();
    loop {
        print!("{} ", style.accent("meraki>"));
        io::stdout().flush()?;
        let Some(next_line) = lines.next() else {
            break;
        };
        let line = next_line?;
        if line.trim().is_empty() {
            continue;
        }
        let mut ctx = ReplContext {
            client: &client,
            config: &mut config,
            config_path: &config_path,
            dataset: &mut dataset,
        };
        match eval_repl_line(&mut ctx, &line).await {
            Ok(out) => {
                for l in &out.lines {
                    println!("{l}");
                }
                if out.action == ReplAction::Quit {
                    break;
                }
            }
            Err(err) => {
                eprintln!("{} {err}", style.bad("error:"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::file_store::PlainFileStore;
    use crate::repl::commands::complete_command;
    use std::sync::Arc;
    use tempfile::TempDir;

    #[test]
    fn shell_words_and_completions() {
        let toks = parse_tokens(r#"msg send "Harry Y." "Question #9" "hello world""#).unwrap();
        assert_eq!(toks.len(), 5);
        assert_eq!(toks[2], "Harry Y.");

        let c = complete_command("as", &[]);
        assert!(c.contains(&"assignments".to_string()));
        let c2 = complete_command("assignments calc", &["AP Calculus BC".to_string()]);
        assert_eq!(c2, vec!["AP Calculus BC".to_string()]);
    }

    #[tokio::test]
    async fn repl_local_commands_work() {
        let dir = TempDir::new().unwrap();
        let cfg_path = dir.path().join("config.toml");
        let mut cfg = AppConfig::default();
        let store = Arc::new(PlainFileStore::new(dir.path().join("session.json")));
        let client = MerakiClient::new(&cfg, store).unwrap();
        let mut ds = None;

        let mut ctx = ReplContext {
            client: &client,
            config: &mut cfg,
            config_path: &cfg_path,
            dataset: &mut ds,
        };

        let out = eval_repl_line(&mut ctx, "goto assignments").await.unwrap();
        assert_eq!(out.action, ReplAction::GotoTab("assignments".into()));

        let out2 = eval_repl_line(&mut ctx, "theme paper").await.unwrap();
        assert_eq!(out2.action, ReplAction::SetTheme("paper".into()));
        assert_eq!(ctx.config.ui.theme, "paper");

        let out3 = eval_repl_line(&mut ctx, "help").await.unwrap();
        assert!(out3.lines.len() > 10);
    }
}
