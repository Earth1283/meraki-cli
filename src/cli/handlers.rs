use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::str::FromStr;

use chrono::Local;
use serde_json::json;

use crate::api::types::{FullDataset, LoginOutcome};
use crate::api::MerakiClient;
use crate::cli::output::*;
use crate::cli::{
    AnnouncementsCmd, AssignmentsCmd, AttendanceCmd, AuthCmd, CalendarCmd, CheckinsCmd,
    ClassesCmd, Command, ConfigCmd, DiscussionsCmd, DraftCmd, FilesCmd, GradesCmd, MerakiCli,
    MessagesCmd, MfaCmd, PortfolioCmd, QuizzesCmd, RecordCmd, RemindersCmd,
};
use crate::config::{AppConfig, GradingScale};
use crate::domain::analytics::{class_grade_stats_with_whatif, target_projection, ProjectionStatus};
use crate::domain::drafts::DraftStore;
use crate::domain::grading::{letter_grade, overall_grade};
use crate::domain::marks::mark_code;
use crate::domain::reminders::ReminderStore;
use crate::domain::snapshot::SnapshotStore;
use crate::domain::submission::{annotation_runs, can_turn_in};
use crate::error::{MerakiError, Result};

pub struct CliContext<'a> {
    pub cli: &'a MerakiCli,
    pub config: AppConfig,
    pub config_path: PathBuf,
    pub client: MerakiClient,
    pub style: CliStyle,
}

impl<'a> CliContext<'a> {
    async fn load_dataset(&self) -> Result<FullDataset> {
        let ds = self.client.fetch_full_dataset().await?;
        let _ = SnapshotStore::default_store().save(&ds.own_user_id, &ds);
        Ok(ds)
    }

    fn note_warnings(&self, ds: &FullDataset) {
        if self.cli.quiet || self.cli.json {
            return;
        }
        for w in &ds.warnings {
            eprintln!("{} {}", self.style.warn("warning:"), w);
        }
    }
}

pub async fn run_command(ctx: &mut CliContext<'_>, cmd: Command) -> Result<()> {
    match cmd {
        Command::Auth { cmd } => handle_auth(ctx, cmd).await,
        Command::Overview => handle_overview(ctx).await,
        Command::Classes { cmd } => handle_classes(ctx, cmd).await,
        Command::Assignments { cmd } => handle_assignments(ctx, cmd).await,
        Command::Grades { cmd } => handle_grades(ctx, cmd).await,
        Command::Messages { cmd } => handle_messages(ctx, cmd).await,
        Command::Announcements { cmd } => handle_announcements(ctx, cmd).await,
        Command::Calendar { cmd } => handle_calendar(ctx, cmd).await,
        Command::Attendance { cmd } => handle_attendance(ctx, cmd).await,
        Command::Checkins { cmd } => handle_checkins(ctx, cmd).await,
        Command::Portfolio { cmd } => handle_portfolio(ctx, cmd).await,
        Command::Files { cmd } => handle_files(ctx, cmd).await,
        Command::Quizzes { cmd } => handle_quizzes(ctx, cmd).await,
        Command::Discussions { cmd } => handle_discussions(ctx, cmd).await,
        Command::Record { cmd } => handle_record(ctx, cmd).await,
        Command::Config { cmd } => handle_config(ctx, cmd),
        Command::Tui | Command::Repl => unreachable!("handled in main"),
    }
}

async fn handle_auth(ctx: &CliContext<'_>, cmd: AuthCmd) -> Result<()> {
    match cmd {
        AuthCmd::Login { email, invisible } => {
            let identity = match email {
                Some(e) => e,
                None => prompt_line("Email or username: ")?,
            };
            let password = prompt_password("Password: ")?;
            match ctx.client.login(&identity, &password, invisible).await? {
                LoginOutcome::SignedIn(s) => {
                    if ctx.cli.json {
                        print_json(&json!({
                            "signed_in": true,
                            "email": s.email,
                            "user_id": s.user_id,
                            "backend": ctx.client.store().backend_name(),
                        }))?;
                    } else if !ctx.cli.quiet {
                        println!(
                            "{} Signed in as {} (stored in {})",
                            ctx.style.good("✓"),
                            ctx.style.bold(&s.email),
                            ctx.client.store().backend_name()
                        );
                    }
                }
                LoginOutcome::MfaRequired(pending) => {
                    let code = prompt_line("2FA verification code (6 digits): ")?;
                    let s = ctx.client.verify_login_code(&pending, &code).await?;
                    if ctx.cli.json {
                        print_json(&json!({
                            "signed_in": true,
                            "mfa": true,
                            "email": s.email,
                            "user_id": s.user_id,
                            "backend": ctx.client.store().backend_name(),
                        }))?;
                    } else if !ctx.cli.quiet {
                        println!(
                            "{} Verified 2FA & signed in as {} (stored in {})",
                            ctx.style.good("✓"),
                            ctx.style.bold(&s.email),
                            ctx.client.store().backend_name()
                        );
                    }
                }
            }
            Ok(())
        }
        AuthCmd::Logout { local } => {
            let uid = ctx.client.get_session().map(|s| s.user_id);
            ctx.client.sign_out(local).await?;
            if let Some(uid) = uid {
                let _ = SnapshotStore::default_store().clear(&uid);
            }
            if ctx.cli.json {
                print_json(&json!({ "logged_out": true, "local_only": local }))?;
            } else if !ctx.cli.quiet {
                println!(
                    "{} Signed out ({})",
                    ctx.style.good("✓"),
                    if local { "local store cleared" } else { "global session revoked" }
                );
            }
            Ok(())
        }
        AuthCmd::Status => {
            let session = ctx.client.get_session();
            if ctx.cli.json {
                print_json(&json!({
                    "logged_in": session.is_some(),
                    "backend": ctx.client.store().backend_name(),
                    "location": ctx.client.store().location_description(),
                    "email": session.as_ref().map(|s| &s.email),
                    "user_id": session.as_ref().map(|s| &s.user_id),
                    "expires_at": session.as_ref().and_then(|s| s.expires_at),
                }))?;
            } else {
                ctx.style.section("Authentication");
                ctx.style.kv("Backend", ctx.client.store().backend_name());
                ctx.style.kv("Location", &ctx.client.store().location_description());
                match session {
                    Some(s) => {
                        ctx.style.kv("Status", &ctx.style.good("Signed in"));
                        ctx.style.kv("Account", &s.email);
                        ctx.style.kv("User ID", &s.user_id);
                        if let Some(exp) = s.expires_at {
                            let rem = exp - chrono::Utc::now().timestamp();
                            ctx.style.kv("Token TTL", &format!("{rem}s"));
                        }
                    }
                    None => ctx.style.kv("Status", &ctx.style.warn("Not signed in")),
                }
            }
            Ok(())
        }
        AuthCmd::Refresh => {
            let s = ctx.client.refresh_session().await?;
            if ctx.cli.json {
                print_json(&json!({ "refreshed": true, "email": s.email, "expires_at": s.expires_at }))?;
            } else if !ctx.cli.quiet {
                println!("{} Session refreshed for {}", ctx.style.good("✓"), s.email);
            }
            Ok(())
        }
        AuthCmd::Mfa { cmd } => handle_mfa(ctx, cmd).await,
    }
}

async fn handle_mfa(ctx: &CliContext<'_>, cmd: MfaCmd) -> Result<()> {
    match cmd {
        MfaCmd::Status => {
            let auth = ctx.client.get_authenticator().await?;
            let backup_left = ctx.client.get_backup_codes_left().await.ok().flatten();
            if ctx.cli.json {
                print_json(&json!({ "authenticator": auth, "backup_codes_left": backup_left }))?;
            } else {
                ctx.style.section("Two-Factor Authentication");
                match auth {
                    Some(a) => {
                        ctx.style.kv("TOTP", &ctx.style.good("Enabled"));
                        ctx.style.kv("Factor ID", &a.id);
                        if let Some(dt) = a.created_at {
                            ctx.style.kv("Created", &dt);
                        }
                    }
                    None => ctx.style.kv("TOTP", &ctx.style.warn("Disabled")),
                }
                if let Some(n) = backup_left {
                    ctx.style.kv("Backup codes", &format!("{n} remaining"));
                }
            }
            Ok(())
        }
        MfaCmd::Enroll => {
            let start = ctx.client.start_enrollment().await?;
            if ctx.cli.json {
                print_json(&start)?;
            } else {
                ctx.style.section("TOTP Enrollment");
                ctx.style.kv("Factor ID", &start.id);
                ctx.style.kv("Secret", &ctx.style.bold(&start.secret));
                println!("\nAdd the secret to your authenticator app, then run:");
                println!("  meraki auth mfa confirm {} <6-digit-code>", start.id);
            }
            Ok(())
        }
        MfaCmd::Confirm { factor_id, code } => {
            ctx.client.confirm_enrollment(&factor_id, &code).await?;
            if ctx.cli.json {
                print_json(&json!({ "confirmed": true, "factor_id": factor_id }))?;
            } else {
                println!("{} Two-factor authentication enabled.", ctx.style.good("✓"));
            }
            Ok(())
        }
        MfaCmd::BackupCodes => {
            let codes = ctx.client.create_backup_codes().await?;
            if ctx.cli.json {
                print_json(&json!({ "codes": codes }))?;
            } else {
                ctx.style.section("New Backup Codes (save these once)");
                for c in &codes {
                    println!("  {}", ctx.style.bold(c));
                }
            }
            Ok(())
        }
        MfaCmd::Disable { code } => {
            let auth = ctx
                .client
                .get_authenticator()
                .await?
                .ok_or_else(|| MerakiError::Validation("2FA is not enabled on this account.".into()))?;
            ctx.client.disable_authenticator(&auth.id, &code).await?;
            if ctx.cli.json {
                print_json(&json!({ "disabled": true }))?;
            } else {
                println!("{} Two-factor authentication disabled.", ctx.style.good("✓"));
            }
            Ok(())
        }
    }
}

async fn handle_overview(ctx: &CliContext<'_>) -> Result<()> {
    let ds = ctx.load_dataset().await?;
    ctx.note_warnings(&ds);
    let overall = overall_grade(&ds, ctx.config.ui.grading_scale);
    let today = Local::now().format("%Y-%m-%d").to_string();
    let upcoming: Vec<_> = ds
        .assignments
        .iter()
        .filter(|a| {
            let done = ds.assignment_submissions.iter().any(|s| {
                s.assignment_id == a.id
                    && matches!(
                        s.status.as_deref(),
                        Some("submitted" | "collected" | "returned")
                    )
            });
            !done && a.due_date.as_deref().map(|d| d >= today.as_str()).unwrap_or(false)
        })
        .take(10)
        .collect();

    if ctx.cli.json {
        print_json(&json!({
            "student_name": ds.own_student_name,
            "student_id": ds.own_student_id,
            "unread_messages": ds.unread_count(),
            "overall": overall.as_ref().map(|o| json!({ "pct": o.pct, "letter": o.letter, "gpa": o.gpa })),
            "upcoming_assignments": upcoming,
            "recent_announcements": ds.announcements.iter().take(5).collect::<Vec<_>>(),
        }))?;
        return Ok(());
    }

    ctx.style.section(&format!(
        "Meraki Overview — {}",
        if ds.own_student_name.is_empty() {
            "Student"
        } else {
            &ds.own_student_name
        }
    ));
    if let Some(o) = overall {
        let gpa_str = o.gpa.map(|g| format!("{g:.2} GPA")).unwrap_or_default();
        ctx.style.kv(
            "Overall",
            &format!("{} ({}) {}", ctx.style.pct(o.pct), ctx.style.bold(o.letter), ctx.style.dim(&gpa_str)),
        );
    }
    ctx.style
        .kv("Classes", &ds.classes.len().to_string());
    ctx.style.kv(
        "Unread msgs",
        &if ds.unread_count() > 0 {
            ctx.style.warn(&ds.unread_count().to_string())
        } else {
            ctx.style.dim("0")
        },
    );

    ctx.style.section("Upcoming Unsubmitted Work");
    if upcoming.is_empty() {
        println!("  {}", ctx.style.dim("Caught up — nothing pending."));
    } else {
        let mut t = ctx.style.table(&["Due", "Class", "Assignment", "Mode", "ID"]);
        for a in upcoming {
            t.add_row([
                a.due_date.as_deref().unwrap_or("—"),
                ds.class_name(&a.class_id),
                &a.title,
                a.submission_mode.as_deref().unwrap_or("—"),
                &short_id(&a.id),
            ]);
        }
        println!("{t}");
    }

    if !ds.announcements.is_empty() {
        ctx.style.section("Recent Announcements");
        for ann in ds.announcements.iter().take(4) {
            println!(
                "  {}  {} {}",
                ctx.style.dim(&ann.created_at.chars().take(10).collect::<String>()),
                ctx.style.bold(&ann.title),
                ctx.style.dim(&format!("({})", short_id(&ann.id)))
            );
        }
    }
    Ok(())
}

async fn handle_classes(ctx: &CliContext<'_>, cmd: ClassesCmd) -> Result<()> {
    let ds = ctx.load_dataset().await?;
    ctx.note_warnings(&ds);
    match cmd {
        ClassesCmd::List => {
            if ctx.cli.json {
                return print_json(&ds.classes);
            }
            let mut t = ctx.style.table(&["Period", "Class", "Teacher", "Room", "Grade", "ID"]);
            for c in &ds.classes {
                let stats = class_grade_stats_with_whatif(&ds, &c.id, None, None);
                let grade_str = stats
                    .current_pct
                    .map(|p| {
                        let lg = letter_grade(Some(p), ctx.config.ui.grading_scale)
                            .map(|l| l.letter)
                            .unwrap_or("");
                        format!("{p:.1}% {lg}")
                    })
                    .unwrap_or_else(|| "—".into());
                t.add_row([
                    c.period.map(|p| p.to_string()).unwrap_or_else(|| "—".into()),
                    c.name.clone(),
                    c.teacher_name.clone().unwrap_or_else(|| "—".into()),
                    c.room.clone().unwrap_or_else(|| "—".into()),
                    grade_str,
                    short_id(&c.id),
                ]);
            }
            println!("{t}");
        }
        ClassesCmd::Show { class } => {
            let c = resolve_class(&ds, &class)?;
            let stats = class_grade_stats_with_whatif(&ds, &c.id, None, None);
            if ctx.cli.json {
                return print_json(&json!({ "class": c, "current_pct": stats.current_pct }));
            }
            ctx.style.section(&c.name);
            ctx.style.kv("ID", &c.id);
            ctx.style.kv("Teacher", c.teacher_name.as_deref().unwrap_or("—"));
            ctx.style.kv("Subject", c.subject.as_deref().unwrap_or("—"));
            ctx.style.kv("Term", c.term.as_deref().unwrap_or("—"));
            ctx.style.kv("Room", c.room.as_deref().unwrap_or("—"));
            if let Some(p) = stats.current_pct {
                ctx.style.kv("Current grade", &ctx.style.pct(p));
            }
        }
        ClassesCmd::Roster { class } => {
            let c = resolve_class(&ds, &class)?;
            let roster: Vec<_> = ds
                .enrollments
                .iter()
                .filter(|e| e.class_id == c.id)
                .collect();
            if ctx.cli.json {
                return print_json(&roster);
            }
            ctx.style.section(&format!("Roster — {}", c.name));
            let mut t = ctx.style.table(&["Student", "Grade", "Number"]);
            for e in roster {
                let name = e
                    .students
                    .as_ref()
                    .map(|s| {
                        format!(
                            "{} {}",
                            s.first_name.as_deref().unwrap_or(""),
                            s.last_name.as_deref().unwrap_or("")
                        )
                        .trim()
                        .to_string()
                    })
                    .unwrap_or_else(|| short_id(&e.student_id));
                let gl = e
                    .students
                    .as_ref()
                    .and_then(|s| s.grade_level)
                    .map(|g| g.to_string())
                    .unwrap_or_else(|| "—".into());
                let num = e
                    .students
                    .as_ref()
                    .and_then(|s| s.student_number.clone())
                    .unwrap_or_else(|| "—".into());
                t.add_row([name, gl, num]);
            }
            println!("{t}");
        }
    }
    Ok(())
}

async fn handle_assignments(ctx: &CliContext<'_>, cmd: AssignmentsCmd) -> Result<()> {
    let ds = ctx.load_dataset().await?;
    ctx.note_warnings(&ds);
    match cmd {
        AssignmentsCmd::List {
            class,
            pending,
            overdue,
        } => {
            let class_id = match class {
                Some(q) => Some(resolve_class(&ds, &q)?.id.clone()),
                None => None,
            };
            let today = Local::now().format("%Y-%m-%d").to_string();
            let filtered: Vec<_> = ds
                .assignments
                .iter()
                .filter(|a| class_id.as_ref().map(|id| &a.class_id == id).unwrap_or(true))
                .filter(|a| {
                    let sub = ds
                        .assignment_submissions
                        .iter()
                        .find(|s| s.assignment_id == a.id);
                    let turned_in = matches!(
                        sub.and_then(|s| s.status.as_deref()),
                        Some("submitted" | "collected" | "returned")
                    );
                    if pending && turned_in {
                        return false;
                    }
                    if overdue {
                        let is_past = a
                            .due_date
                            .as_deref()
                            .map(|d| d < today.as_str())
                            .unwrap_or(false);
                        return is_past && !turned_in;
                    }
                    true
                })
                .collect();

            if ctx.cli.json {
                return print_json(&filtered);
            }
            let mut t = ctx
                .style
                .table(&["Due", "Class", "Title", "Pts", "Status", "ID"]);
            for a in filtered {
                let sub = ds
                    .assignment_submissions
                    .iter()
                    .find(|s| s.assignment_id == a.id);
                let status = sub
                    .and_then(|s| s.status.as_deref())
                    .unwrap_or("not started");
                t.add_row([
                    a.due_date.as_deref().unwrap_or("—").to_string(),
                    ds.class_name(&a.class_id).to_string(),
                    a.title.clone(),
                    a.points_possible
                        .map(|p| format!("{p:.0}"))
                        .unwrap_or_else(|| "—".into()),
                    status.to_string(),
                    short_id(&a.id),
                ]);
            }
            println!("{t}");
        }
        AssignmentsCmd::Show { assignment } => {
            let a = resolve_assignment(&ds, &assignment)?;
            let sub = ds
                .assignment_submissions
                .iter()
                .find(|s| s.assignment_id == a.id);
            let grade = ds.grades.iter().find(|g| g.assignment_id == a.id);
            let annotations = if let Some(s) = sub {
                ctx.client
                    .get_submission_annotations(&s.id)
                    .await
                    .unwrap_or_default()
            } else {
                Vec::new()
            };

            if ctx.cli.json {
                return print_json(&json!({
                    "assignment": a,
                    "submission": sub,
                    "grade": grade,
                    "annotations": annotations,
                }));
            }
            ctx.style.section(&a.title);
            ctx.style.kv("ID", &a.id);
            ctx.style.kv("Class", ds.class_name(&a.class_id));
            ctx.style.kv("Due", a.due_date.as_deref().unwrap_or("—"));
            ctx.style.kv("Category", a.category.as_deref().unwrap_or("—"));
            ctx.style.kv(
                "Points",
                &a.points_possible
                    .map(|p| format!("{p}"))
                    .unwrap_or_else(|| "—".into()),
            );
            ctx.style
                .kv("Mode", a.submission_mode.as_deref().unwrap_or("—"));
            if let Some(desc) = &a.description {
                println!("\n{desc}");
            }
            if let Some(g) = grade {
                ctx.style.section("Grade");
                ctx.style.kv(
                    "Score",
                    &g.points_earned
                        .map(|p| format!("{p}"))
                        .unwrap_or_else(|| "—".into()),
                );
                if let Some(c) = &g.comment {
                    ctx.style.kv("Comment", c);
                }
            }
            if let Some(s) = sub {
                ctx.style.section("Your Submission");
                ctx.style
                    .kv("Status", s.status.as_deref().unwrap_or("—"));
                if let Some(f) = s.file_uploads.as_ref().and_then(|f| f.file_name.as_deref()) {
                    ctx.style.kv("File", f);
                }
                if let Some(body) = &s.body {
                    println!();
                    let runs = annotation_runs(body, &annotations);
                    for run in runs {
                        if run.marks.is_empty() {
                            print!("{}", run.text);
                        } else {
                            print!(
                                "{}[{}]",
                                ctx.style.warn(&run.text),
                                run.ends
                                    .iter()
                                    .map(|n| n.to_string())
                                    .collect::<Vec<_>>()
                                    .join(",")
                            );
                        }
                    }
                    println!();
                }
                if !annotations.is_empty() {
                    ctx.style.section("Teacher Annotations");
                    for (i, ann) in annotations.iter().enumerate() {
                        println!(
                            "  [{}] {} — {}",
                            i + 1,
                            ann.mark_label
                                .as_deref()
                                .or(ann.mark_code.as_deref())
                                .unwrap_or("Note"),
                            ann.comment.as_deref().unwrap_or("")
                        );
                    }
                }
            }
        }
        AssignmentsCmd::Submit(args) => {
            let a = resolve_assignment(&ds, &args.assignment)?;
            let student_id = ds
                .own_student_id
                .as_deref()
                .ok_or_else(|| MerakiError::Validation("No student record found.".into()))?;
            let sub = ds
                .assignment_submissions
                .iter()
                .find(|s| s.assignment_id == a.id);
            if !can_turn_in(a, sub) {
                return Err(MerakiError::Validation(
                    "Assignment cannot be turned in online (locked or not online mode).".into(),
                ));
            }
            let existing_body = sub.and_then(|s| s.body.clone()).unwrap_or_default();
            let body = if args.editor {
                open_in_editor(&args.body.unwrap_or(existing_body))?
            } else {
                args.body.unwrap_or(existing_body)
            };

            let is_final = !args.draft;
            if is_final && !args.yes && !ctx.cli.json {
                let file_note = args
                    .file
                    .as_ref()
                    .map(|p| format!(" + file {}", p.display()))
                    .unwrap_or_default();
                if !confirm(&format!("Turn in '{}'{}?", a.title, file_note))? {
                    println!("Cancelled.");
                    return Ok(());
                }
            }

            let sub_id = ctx
                .client
                .turn_in_assignment(a, student_id, &body, args.file.as_deref(), is_final)
                .await?;
            let _ = DraftStore::default_store().remove(&ds.own_user_id, &a.id);

            if ctx.cli.json {
                print_json(&json!({
                    "submission_id": sub_id,
                    "assignment_id": a.id,
                    "status": if is_final { "submitted" } else { "draft" },
                }))?;
            } else {
                println!(
                    "{} {} '{}' ({})",
                    ctx.style.good("✓"),
                    if is_final { "Turned in" } else { "Saved draft for" },
                    a.title,
                    short_id(&sub_id)
                );
            }
        }
        AssignmentsCmd::Draft { cmd } => handle_draft(ctx, &ds, cmd).await?,
        AssignmentsCmd::Annotations { submission_id } => {
            let anns = ctx
                .client
                .get_submission_annotations(&submission_id)
                .await?;
            if ctx.cli.json {
                return print_json(&anns);
            }
            let mut t = ctx.style.table(&["#", "Mark", "Excerpt", "Comment"]);
            for (i, a) in anns.iter().enumerate() {
                t.add_row([
                    (i + 1).to_string(),
                    a.mark_label
                        .clone()
                        .or_else(|| a.mark_code.clone())
                        .unwrap_or_default(),
                    a.excerpt.clone().unwrap_or_default(),
                    a.comment.clone().unwrap_or_default(),
                ]);
            }
            println!("{t}");
        }
        AssignmentsCmd::Rubric { assignment } => {
            let a = resolve_assignment(&ds, &assignment)?;
            let rubric_id = a.rubric_id.as_deref().ok_or_else(|| {
                MerakiError::Validation("This assignment has no rubric attached.".into())
            })?;
            let (rubric, score) = ctx.client.get_rubric_scoring(rubric_id, &a.id).await?;
            if ctx.cli.json {
                return print_json(&json!({ "rubric": rubric, "score": score }));
            }
            if let Some(r) = rubric {
                ctx.style
                    .section(r.title.as_deref().unwrap_or("Rubric"));
                if let Some(d) = r.description {
                    println!("  {d}");
                }
                if let Some(tp) = r.total_points {
                    ctx.style.kv("Total points", &format!("{tp}"));
                }
                if let Some(criteria) = r.criteria {
                    println!("{}", serde_json::to_string_pretty(&criteria)?);
                }
            }
            if let Some(sc) = score {
                ctx.style.section("Your Rubric Score");
                if let Some(p) = sc.points_earned {
                    ctx.style.kv("Points earned", &format!("{p}"));
                }
                if let Some(c) = sc.comment {
                    ctx.style.kv("Comment", &c);
                }
            }
        }
    }
    Ok(())
}

async fn handle_draft(ctx: &CliContext<'_>, ds: &FullDataset, cmd: DraftCmd) -> Result<()> {
    let store = DraftStore::default_store();
    match cmd {
        DraftCmd::List => {
            let drafts = store.list(&ds.own_user_id)?;
            if ctx.cli.json {
                return print_json(&drafts);
            }
            let mut t = ctx.style.table(&["Assignment", "Chars", "File", "Cloud Dirty"]);
            for d in drafts {
                let title = ds
                    .assignments
                    .iter()
                    .find(|a| a.id == d.assignment_id)
                    .map(|a| a.title.clone())
                    .unwrap_or_else(|| short_id(&d.assignment_id));
                t.add_row([
                    title,
                    d.body.len().to_string(),
                    d.file_path.unwrap_or_else(|| "—".into()),
                    if d.cloud_dirty { "yes" } else { "no" }.into(),
                ]);
            }
            println!("{t}");
        }
        DraftCmd::Save {
            assignment,
            body,
            file,
            editor,
            cloud,
        } => {
            let a = resolve_assignment(ds, &assignment)?;
            let prev = store.read(&ds.own_user_id, &a.id)?;
            let base = body.unwrap_or_else(|| prev.map(|p| p.body).unwrap_or_default());
            let final_body = if editor { open_in_editor(&base)? } else { base };
            let file_str = file.as_ref().map(|p| p.display().to_string());
            if cloud {
                let sid = ds
                    .own_student_id
                    .as_deref()
                    .ok_or_else(|| MerakiError::Validation("No student record found.".into()))?;
                ctx.client
                    .save_cloud_draft(a, sid, &final_body, file.as_deref())
                    .await?;
            }
            let saved = store.save_text(
                &ds.own_user_id,
                &a.id,
                final_body,
                file_str,
                !cloud,
                if cloud { Some(chrono::Utc::now().timestamp()) } else { None },
            )?;
            if ctx.cli.json {
                return print_json(&saved);
            }
            println!(
                "{} Draft saved {} for '{}'",
                ctx.style.good("✓"),
                if cloud { "(local + cloud)" } else { "(local)" },
                a.title
            );
        }
        DraftCmd::Discard { assignment } => {
            let a = resolve_assignment(ds, &assignment)?;
            let removed = store.remove(&ds.own_user_id, &a.id)?;
            if ctx.cli.json {
                return print_json(&json!({ "discarded": removed, "assignment_id": a.id }));
            }
            if removed {
                println!("{} Discarded local draft for '{}'", ctx.style.good("✓"), a.title);
            } else {
                println!("No local draft found for '{}'", a.title);
            }
        }
    }
    Ok(())
}

async fn handle_grades(ctx: &CliContext<'_>, cmd: GradesCmd) -> Result<()> {
    let ds = ctx.load_dataset().await?;
    ctx.note_warnings(&ds);
    match cmd {
        GradesCmd::List { class } => {
            let class_id = match class {
                Some(q) => Some(resolve_class(&ds, &q)?.id.clone()),
                None => None,
            };
            let rows: Vec<_> = ds
                .grades
                .iter()
                .filter(|g| {
                    class_id
                        .as_ref()
                        .map(|cid| {
                            g.assignments
                                .as_ref()
                                .and_then(|a| a.class_id.as_deref())
                                == Some(cid.as_str())
                        })
                        .unwrap_or(true)
                })
                .collect();
            if ctx.cli.json {
                return print_json(&rows);
            }
            let mut t = ctx
                .style
                .table(&["Class", "Assignment", "Score", "Pct", "Comment"]);
            for g in rows {
                let cls = g
                    .assignments
                    .as_ref()
                    .and_then(|a| a.class_id.as_deref())
                    .map(|id| ds.class_name(id))
                    .unwrap_or("—");
                let title = g
                    .assignments
                    .as_ref()
                    .and_then(|a| a.title.as_deref())
                    .unwrap_or("—");
                let possible = g.assignments.as_ref().and_then(|a| a.points_possible);
                let score = match (g.points_earned, possible) {
                    (Some(e), Some(p)) => format!("{e:.1}/{p:.1}"),
                    (Some(e), None) => format!("{e:.1}"),
                    (None, _) => mark_code(g.comment.as_deref()).unwrap_or_else(|| "—".into()),
                };
                let pct = match (g.points_earned, possible) {
                    (Some(e), Some(p)) if p > 0.0 => format!("{:.1}%", (e / p) * 100.0),
                    _ => "—".into(),
                };
                t.add_row([
                    cls,
                    title,
                    &score,
                    &pct,
                    g.comment.as_deref().unwrap_or(""),
                ]);
            }
            println!("{t}");
        }
        GradesCmd::Gpa { scale } => {
            let s = match scale {
                Some(ref raw) => GradingScale::from_str(raw)?,
                None => ctx.config.ui.grading_scale,
            };
            let overall = overall_grade(&ds, s);
            if ctx.cli.json {
                return print_json(&overall.as_ref().map(|o| {
                    json!({
                        "pct": o.pct,
                        "letter": o.letter,
                        "points": o.points,
                        "gpa": o.gpa,
                        "class_count": o.class_count,
                        "scale": o.scale.as_str(),
                    })
                }));
            }
            ctx.style.section("Overall Grade & GPA");
            match overall {
                Some(o) => {
                    ctx.style.kv("Scale", o.scale.as_str());
                    ctx.style.kv(
                        "Overall",
                        &format!("{} ({})", ctx.style.pct(o.pct), ctx.style.bold(o.letter)),
                    );
                    if let Some(gpa) = o.gpa {
                        ctx.style.kv(
                            "Unweighted GPA",
                            &format!("{:.3} (across {} classes)", gpa, o.class_count),
                        );
                    }
                }
                None => println!("  {}", ctx.style.dim("No graded work yet.")),
            }
        }
        GradesCmd::Analytics { class, target } => {
            let c = resolve_class(&ds, &class)?;
            let stats = class_grade_stats_with_whatif(&ds, &c.id, None, None);
            let proj = target_projection(&stats, target);
            if ctx.cli.json {
                return print_json(&json!({
                    "class": c.name,
                    "current_pct": stats.current_pct,
                    "low_pct": stats.low_pct,
                    "high_pct": stats.high_pct,
                    "earned_points": stats.earned_points,
                    "graded_possible": stats.graded_possible,
                    "remaining_possible": stats.remaining_possible,
                    "projection_status": format!("{:?}", proj.status),
                    "required_avg_pct": proj.required_avg_pct,
                }));
            }
            ctx.style.section(&format!("Analytics — {}", c.name));
            if let Some(p) = stats.current_pct {
                ctx.style
                    .kv("Current", &format!("{} {}", ctx.style.pct(p), ctx.style.bar(p, 18)));
            }
            if let (Some(lo), Some(hi)) = (stats.low_pct, stats.high_pct) {
                ctx.style.kv("Range", &format!("{lo:.1}% – {hi:.1}%"));
            }
            ctx.style.kv(
                "Points",
                &format!(
                    "{:.1} / {:.1} ({:.1} remaining)",
                    stats.earned_points, stats.graded_possible, stats.remaining_possible
                ),
            );
            let msg = match proj.status {
                ProjectionStatus::Final => "No remaining ungraded points".to_string(),
                ProjectionStatus::Guaranteed => format!("Target {target:.0}% is already guaranteed"),
                ProjectionStatus::Unreachable => format!(
                    "Target {target:.0}% unreachable (max {:.1}%)",
                    proj.max_achievable_pct.unwrap_or(0.0)
                ),
                ProjectionStatus::OnTrack => format!(
                    "Need {:.1}% average on remaining work for {target:.0}%",
                    proj.required_avg_pct.unwrap_or(0.0)
                ),
            };
            ctx.style.kv("Projection", &msg);

            if !stats.category_breakdown.is_empty() {
                ctx.style.section("Category Breakdown");
                let mut t = ctx.style.table(&["Category", "Earned", "Possible", "Percent"]);
                for cat in &stats.category_breakdown {
                    t.add_row([
                        cat.category.clone(),
                        format!("{:.1}", cat.earned),
                        format!("{:.1}", cat.possible),
                        format!("{:.1}%", cat.pct),
                    ]);
                }
                println!("{t}");
            }
        }
        GradesCmd::Whatif {
            class,
            scores,
            extra,
        } => {
            let c = resolve_class(&ds, &class)?;
            let mut map = HashMap::new();
            for spec in scores {
                let (a_q, pts_str) = spec.split_once('=').ok_or_else(|| {
                    MerakiError::Validation(format!("expected ASSIGNMENT=POINTS, got '{spec}'"))
                })?;
                let pts: f64 = pts_str.trim().parse().map_err(|_| {
                    MerakiError::Validation(format!("invalid points '{pts_str}'"))
                })?;
                let assign = ds
                    .assignments
                    .iter()
                    .filter(|a| a.class_id == c.id)
                    .find(|a| {
                        a.id == a_q.trim()
                            || a.title
                                .to_ascii_lowercase()
                                .contains(&a_q.trim().to_ascii_lowercase())
                    })
                    .ok_or_else(|| {
                        MerakiError::Validation(format!(
                            "no assignment matching '{a_q}' in {}",
                            c.name
                        ))
                    })?;
                map.insert(assign.id.clone(), pts);
            }
            let extra_pair = if let Some(ex) = extra {
                let (e_s, p_s) = ex.split_once('/').ok_or_else(|| {
                    MerakiError::Validation("expected --extra EARNED/POSSIBLE".into())
                })?;
                Some((
                    e_s.trim().parse::<f64>().map_err(|_| MerakiError::Validation("bad earned".into()))?,
                    p_s.trim().parse::<f64>().map_err(|_| MerakiError::Validation("bad possible".into()))?,
                ))
            } else {
                None
            };

            let before = class_grade_stats_with_whatif(&ds, &c.id, None, None);
            let after = class_grade_stats_with_whatif(&ds, &c.id, Some(&map), extra_pair);
            if ctx.cli.json {
                return print_json(&json!({
                    "class": c.name,
                    "before_pct": before.current_pct,
                    "after_pct": after.current_pct,
                }));
            }
            ctx.style.section(&format!("What-If — {}", c.name));
            ctx.style.kv(
                "Before",
                &before
                    .current_pct
                    .map(|p| ctx.style.pct(p))
                    .unwrap_or_else(|| "—".into()),
            );
            ctx.style.kv(
                "Simulated",
                &after
                    .current_pct
                    .map(|p| ctx.style.pct(p))
                    .unwrap_or_else(|| "—".into()),
            );
        }
        GradesCmd::ReportCards => {
            let published: Vec<_> = ds
                .report_cards
                .iter()
                .filter(|r| r.published.unwrap_or(false))
                .collect();
            if ctx.cli.json {
                return print_json(&published);
            }
            let mut t = ctx.style.table(&["Class", "Term", "Grade", "Letter", "Comment"]);
            for r in published {
                t.add_row([
                    ds.class_name(&r.class_id).to_string(),
                    r.term.clone().unwrap_or_else(|| "—".into()),
                    r.grade_pct.map(|p| format!("{p:.1}%")).unwrap_or_else(|| "—".into()),
                    r.letter.clone().unwrap_or_else(|| "—".into()),
                    r.comment.clone().unwrap_or_default(),
                ]);
            }
            println!("{t}");
        }
    }
    Ok(())
}

async fn handle_messages(ctx: &CliContext<'_>, cmd: MessagesCmd) -> Result<()> {
    let ds = ctx.load_dataset().await?;
    ctx.note_warnings(&ds);
    match cmd {
        MessagesCmd::List { unread, threads } => {
            if threads {
                let mut grouped: BTreeMap<String, (String, usize, String)> = BTreeMap::new();
                for m in &ds.messages {
                    let partner = if m.sender_id == ds.own_user_id {
                        &m.recipient_id
                    } else {
                        &m.sender_id
                    };
                    let entry = grouped.entry(partner.clone()).or_insert_with(|| {
                        (
                            ds.participant_name(partner),
                            0usize,
                            m.subject.clone().unwrap_or_default(),
                        )
                    });
                    if !m.read && m.recipient_id == ds.own_user_id {
                        entry.1 += 1;
                    }
                }
                if ctx.cli.json {
                    return print_json(&grouped);
                }
                let mut t = ctx.style.table(&["Partner", "Unread", "Latest Subject", "ID"]);
                for (pid, (name, un, subj)) in grouped {
                    t.add_row([name, un.to_string(), subj, short_id(&pid)]);
                }
                println!("{t}");
                return Ok(());
            }

            let msgs: Vec<_> = ds
                .messages
                .iter()
                .filter(|m| !unread || (!m.read && m.recipient_id == ds.own_user_id))
                .collect();
            if ctx.cli.json {
                return print_json(&msgs);
            }
            let mut t = ctx.style.table(&["Date", "From", "To", "Subject", "Read", "ID"]);
            for m in msgs {
                t.add_row([
                    m.created_at.chars().take(10).collect(),
                    ds.participant_name(&m.sender_id),
                    ds.participant_name(&m.recipient_id),
                    m.subject.clone().unwrap_or_else(|| "(no subject)".into()),
                    if m.read { "yes" } else { "NO" }.into(),
                    short_id(&m.id),
                ]);
            }
            println!("{t}");
        }
        MessagesCmd::Thread { partner } => {
            let (pid, pname) = resolve_recipient_id(&ds, &partner)?;
            let mut msgs: Vec<_> = ds
                .messages
                .iter()
                .filter(|m| {
                    (m.sender_id == pid && m.recipient_id == ds.own_user_id)
                        || (m.recipient_id == pid && m.sender_id == ds.own_user_id)
                })
                .collect();
            msgs.sort_by(|a, b| a.created_at.cmp(&b.created_at));
            if ctx.cli.json {
                return print_json(&msgs);
            }
            ctx.style.section(&format!("Thread with {pname}"));
            for m in msgs {
                let who = if m.sender_id == ds.own_user_id {
                    ctx.style.accent("You")
                } else {
                    ctx.style.bold(&pname)
                };
                println!(
                    "\n{}  {}  {}",
                    who,
                    ctx.style.dim(&m.created_at.chars().take(16).collect::<String>()),
                    ctx.style.dim(m.subject.as_deref().unwrap_or(""))
                );
                println!("  {}", m.body);
            }
        }
        MessagesCmd::Send {
            to,
            subject,
            body,
            editor,
            no_notify,
        } => {
            let (rid, rname) = resolve_recipient_id(&ds, &to)?;
            let text = if editor {
                open_in_editor(&body.unwrap_or_default())?
            } else {
                match body {
                    Some(b) => b,
                    None => prompt_line("Message body: ")?,
                }
            };
            let (id, notified) = ctx
                .client
                .send_message(&rid, &subject, &text, !no_notify)
                .await?;
            if ctx.cli.json {
                return print_json(&json!({ "id": id, "recipient": rname, "notified": notified }));
            }
            println!(
                "{} Sent message to {} ({})",
                ctx.style.good("✓"),
                rname,
                short_id(&id)
            );
        }
        MessagesCmd::Read { target } => {
            if let Some(m) = ds
                .messages
                .iter()
                .find(|m| m.id == target || m.id.starts_with(&target))
            {
                ctx.client.mark_message_read(&m.id).await?;
                if ctx.cli.json {
                    return print_json(&json!({ "marked_read": [m.id] }));
                }
                println!("{} Marked message {} read", ctx.style.good("✓"), short_id(&m.id));
            } else {
                let (pid, pname) = resolve_recipient_id(&ds, &target)?;
                let unread: Vec<_> = ds
                    .messages
                    .iter()
                    .filter(|m| !m.read && m.recipient_id == ds.own_user_id && m.sender_id == pid)
                    .collect();
                for m in &unread {
                    ctx.client.mark_message_read(&m.id).await?;
                }
                if ctx.cli.json {
                    return print_json(&json!({ "marked_read_count": unread.len(), "partner": pname }));
                }
                println!(
                    "{} Marked {} message(s) from {} read",
                    ctx.style.good("✓"),
                    unread.len(),
                    pname
                );
            }
        }
        MessagesCmd::Contacts => {
            if ctx.cli.json {
                return print_json(&ds.message_contacts);
            }
            let mut t = ctx.style.table(&["Name", "Role / Class", "ID"]);
            for c in &ds.message_contacts {
                t.add_row([
                    c.full_name.clone(),
                    c.label.clone().unwrap_or_else(|| "—".into()),
                    short_id(&c.id),
                ]);
            }
            println!("{t}");
        }
    }
    Ok(())
}

async fn handle_announcements(ctx: &CliContext<'_>, cmd: AnnouncementsCmd) -> Result<()> {
    let ds = ctx.load_dataset().await?;
    ctx.note_warnings(&ds);
    match cmd {
        AnnouncementsCmd::List => {
            if ctx.cli.json {
                return print_json(&ds.announcements);
            }
            let mut t = ctx.style.table(&["Date", "Audience", "Title", "ID"]);
            for a in &ds.announcements {
                t.add_row([
                    a.created_at.chars().take(10).collect(),
                    a.audience.clone().unwrap_or_else(|| "—".into()),
                    a.title.clone(),
                    short_id(&a.id),
                ]);
            }
            println!("{t}");
        }
        AnnouncementsCmd::Show { announcement } => {
            let a = resolve_announcement(&ds, &announcement)?;
            if ctx.cli.json {
                return print_json(a);
            }
            ctx.style.section(&a.title);
            ctx.style.kv("Date", &a.created_at);
            ctx.style.kv("Audience", a.audience.as_deref().unwrap_or("—"));
            println!("\n{}", a.body);
        }
    }
    Ok(())
}

async fn handle_calendar(ctx: &CliContext<'_>, cmd: CalendarCmd) -> Result<()> {
    match cmd {
        CalendarCmd::List { month } => {
            let ds = ctx.load_dataset().await?;
            ctx.note_warnings(&ds);
            let reminders = ReminderStore::default_store().list().unwrap_or_default();
            let events: Vec<_> = ds
                .calendar
                .iter()
                .filter(|e| month.as_ref().map(|m| e.event_date.starts_with(m)).unwrap_or(true))
                .collect();
            let rems: Vec<_> = reminders
                .iter()
                .filter(|r| month.as_ref().map(|m| r.date.starts_with(m)).unwrap_or(true))
                .collect();
            if ctx.cli.json {
                return print_json(&json!({ "events": events, "reminders": rems }));
            }
            let mut t = ctx.style.table(&["Date", "Kind", "Title", "Location / Note"]);
            for e in events {
                t.add_row([
                    e.event_date.clone(),
                    "event".into(),
                    e.title.clone(),
                    e.location.clone().unwrap_or_default(),
                ]);
            }
            for r in rems {
                t.add_row([
                    r.date.clone(),
                    "reminder".into(),
                    r.title.clone(),
                    r.note.clone().unwrap_or_default(),
                ]);
            }
            println!("{t}");
        }
        CalendarCmd::Reminders { cmd } => {
            let store = ReminderStore::default_store();
            match cmd {
                RemindersCmd::List => {
                    let items = store.list()?;
                    if ctx.cli.json {
                        return print_json(&items);
                    }
                    let mut t = ctx.style.table(&["Date", "Title", "Note", "ID"]);
                    for r in items {
                        t.add_row([
                            r.date,
                            r.title,
                            r.note.unwrap_or_default(),
                            short_id(&r.id),
                        ]);
                    }
                    println!("{t}");
                }
                RemindersCmd::Add { title, date, note } => {
                    let item = store.add(&title, &date, note.as_deref())?;
                    if ctx.cli.json {
                        return print_json(&item);
                    }
                    println!(
                        "{} Added reminder '{}' on {} ({})",
                        ctx.style.good("✓"),
                        item.title,
                        item.date,
                        short_id(&item.id)
                    );
                }
                RemindersCmd::Rm { id } => {
                    let ok = store.remove(&id)?;
                    if ctx.cli.json {
                        return print_json(&json!({ "removed": ok }));
                    }
                    if ok {
                        println!("{} Removed reminder", ctx.style.good("✓"));
                    } else {
                        return Err(MerakiError::Validation(format!("no reminder matching '{id}'")));
                    }
                }
            }
        }
    }
    Ok(())
}

async fn handle_attendance(ctx: &CliContext<'_>, cmd: AttendanceCmd) -> Result<()> {
    let ds = ctx.load_dataset().await?;
    ctx.note_warnings(&ds);
    let AttendanceCmd::List { class } = cmd;
    let class_id = match class {
        Some(q) => Some(resolve_class(&ds, &q)?.id.clone()),
        None => None,
    };
    let rows: Vec<_> = ds
        .attendance
        .iter()
        .filter(|r| class_id.as_ref().map(|c| r.class_id.as_deref() == Some(c.as_str())).unwrap_or(true))
        .collect();
    if ctx.cli.json {
        return print_json(&rows);
    }
    let mut t = ctx.style.table(&["Date", "Class", "Status", "Note"]);
    for r in rows {
        t.add_row([
            r.date.clone(),
            r.class_id
                .as_deref()
                .map(|id| ds.class_name(id))
                .unwrap_or("—")
                .to_string(),
            r.status.clone(),
            r.note.clone().unwrap_or_default(),
        ]);
    }
    println!("{t}");
    Ok(())
}

async fn handle_checkins(ctx: &CliContext<'_>, cmd: CheckinsCmd) -> Result<()> {
    let ds = ctx.load_dataset().await?;
    ctx.note_warnings(&ds);
    match cmd {
        CheckinsCmd::List => {
            if ctx.cli.json {
                return print_json(&json!({
                    "unavailable": ds.checkins_unavailable,
                    "checkins": ds.checkins,
                }));
            }
            if ds.checkins_unavailable && ds.checkins.is_empty() {
                println!(
                    "{}",
                    ctx.style.warn("Check-ins are currently returning 403 from Meraki's backend (known server-side regression).")
                );
                return Ok(());
            }
            let mut t = ctx.style.table(&["Date", "Mood", "Note"]);
            for c in &ds.checkins {
                t.add_row([
                    c.date.clone(),
                    format!("{}/5", c.mood),
                    c.note.clone().unwrap_or_default(),
                ]);
            }
            println!("{t}");
        }
        CheckinsCmd::Add { mood, note, date } => {
            let sid = ds
                .own_student_id
                .as_deref()
                .ok_or_else(|| MerakiError::Validation("No student record found.".into()))?;
            let date_str = date.unwrap_or_else(|| Local::now().format("%Y-%m-%d").to_string());
            let id = ctx
                .client
                .create_checkin(sid, mood, note.as_deref(), &date_str)
                .await?;
            if ctx.cli.json {
                return print_json(&json!({ "id": id, "mood": mood, "date": date_str }));
            }
            println!(
                "{} Checked in (mood {}/5 on {})",
                ctx.style.good("✓"),
                mood,
                date_str
            );
        }
    }
    Ok(())
}

async fn handle_portfolio(ctx: &CliContext<'_>, cmd: PortfolioCmd) -> Result<()> {
    let ds = ctx.load_dataset().await?;
    ctx.note_warnings(&ds);
    match cmd {
        PortfolioCmd::List => {
            if ctx.cli.json {
                return print_json(&ds.portfolio);
            }
            let mut t = ctx.style.table(&["Title", "Kind", "Link", "ID"]);
            for p in &ds.portfolio {
                t.add_row([
                    p.title.clone(),
                    p.kind.clone().unwrap_or_else(|| "artifact".into()),
                    p.link.clone().unwrap_or_default(),
                    short_id(&p.id),
                ]);
            }
            println!("{t}");
        }
        PortfolioCmd::Add { title, link, desc } => {
            let sid = ds
                .own_student_id
                .as_deref()
                .ok_or_else(|| MerakiError::Validation("No student record found.".into()))?;
            let id = ctx
                .client
                .add_portfolio_item(sid, &title, desc.as_deref(), link.as_deref())
                .await?;
            if ctx.cli.json {
                return print_json(&json!({ "id": id, "title": title }));
            }
            println!("{} Added portfolio item '{}' ({})", ctx.style.good("✓"), title, short_id(&id));
        }
        PortfolioCmd::Rm { item } => {
            let p = resolve_portfolio(&ds, &item)?;
            ctx.client.delete_portfolio_item(&p.id).await?;
            if ctx.cli.json {
                return print_json(&json!({ "deleted": p.id }));
            }
            println!("{} Removed portfolio item '{}'", ctx.style.good("✓"), p.title);
        }
    }
    Ok(())
}

async fn handle_files(ctx: &CliContext<'_>, cmd: FilesCmd) -> Result<()> {
    let ds = ctx.load_dataset().await?;
    ctx.note_warnings(&ds);
    match cmd {
        FilesCmd::List { class } => {
            let class_id = match class {
                Some(q) => Some(resolve_class(&ds, &q)?.id.clone()),
                None => None,
            };
            let rows: Vec<_> = ds
                .file_uploads
                .iter()
                .filter(|f| class_id.as_ref().map(|c| f.class_id.as_deref() == Some(c.as_str())).unwrap_or(true))
                .collect();
            if ctx.cli.json {
                return print_json(&rows);
            }
            let mut t = ctx.style.table(&["Class", "File", "Bytes", "ID"]);
            for f in rows {
                t.add_row([
                    f.class_id
                        .as_deref()
                        .map(|id| ds.class_name(id))
                        .unwrap_or("—")
                        .to_string(),
                    f.file_name.clone(),
                    f.size_bytes.map(|b| b.to_string()).unwrap_or_else(|| "—".into()),
                    short_id(&f.id),
                ]);
            }
            println!("{t}");
        }
        FilesCmd::Download { file, out } => {
            let f = resolve_file(&ds, &file)?;
            let dest = out.unwrap_or_else(|| PathBuf::from(&f.file_name));
            let bytes = ctx.client.download_file(&f.storage_path, &dest).await?;
            if ctx.cli.json {
                return print_json(&json!({ "path": dest, "bytes": bytes }));
            }
            println!(
                "{} Downloaded {} ({bytes} bytes) -> {}",
                ctx.style.good("✓"),
                f.file_name,
                dest.display()
            );
        }
    }
    Ok(())
}

async fn handle_quizzes(ctx: &CliContext<'_>, cmd: QuizzesCmd) -> Result<()> {
    let ds = ctx.load_dataset().await?;
    ctx.note_warnings(&ds);
    match cmd {
        QuizzesCmd::List => {
            if ctx.cli.json {
                return print_json(&ds.assessments);
            }
            let mut t = ctx.style.table(&["Class", "Title", "Due", "Limit", "ID"]);
            for a in &ds.assessments {
                t.add_row([
                    a.classes
                        .as_ref()
                        .and_then(|c| c.name.as_deref())
                        .unwrap_or_else(|| ds.class_name(&a.class_id))
                        .to_string(),
                    a.title.clone(),
                    a.due_at
                        .as_deref()
                        .map(|s| s.chars().take(16).collect())
                        .unwrap_or_else(|| "—".into()),
                    a.time_limit_minutes
                        .map(|m| format!("{m}m"))
                        .unwrap_or_else(|| "—".into()),
                    short_id(&a.id),
                ]);
            }
            println!("{t}");
        }
        QuizzesCmd::Show { quiz } => {
            let a = resolve_assessment(&ds, &quiz)?;
            let sub = ds
                .assessment_submissions
                .iter()
                .find(|s| s.assessment_id == a.id);
            if ctx.cli.json {
                return print_json(&json!({ "assessment": a, "submission": sub }));
            }
            ctx.style.section(&a.title);
            ctx.style.kv("Class", ds.class_name(&a.class_id));
            ctx.style.kv("Due", a.due_at.as_deref().unwrap_or("—"));
            if let Some(inst) = &a.instructions {
                println!("\n{inst}");
            }
            if let Some(s) = sub {
                ctx.style.section("Latest Attempt");
                ctx.style.kv("Status", s.status.as_deref().unwrap_or("—"));
                ctx.style.kv(
                    "Auto score",
                    &format!(
                        "{} / {}",
                        s.auto_score.map(|v| format!("{v}")).unwrap_or_else(|| "—".into()),
                        s.total_points.map(|v| format!("{v}")).unwrap_or_else(|| "—".into()),
                    ),
                );
            }
        }
        QuizzesCmd::Questions { quiz } => {
            let a = resolve_assessment(&ds, &quiz)?;
            let qs = ctx.client.get_assessment_questions(&a.id).await?;
            if ctx.cli.json {
                return print_json(&qs);
            }
            ctx.style.section(&format!("Questions — {}", a.title));
            for (i, q) in qs.iter().enumerate() {
                println!("\n  {}. {} ({})", i + 1, ctx.style.bold(q.display_prompt()), short_id(&q.id));
                for (oi, opt) in q.display_options().iter().enumerate() {
                    println!("     [{oi}] {opt}");
                }
            }
        }
        QuizzesCmd::Submit { quiz, answers } => {
            let a = resolve_assessment(&ds, &quiz)?;
            let parsed = if answers.is_empty() {
                let qs = ctx.client.get_assessment_questions(&a.id).await?;
                let mut picked = Vec::new();
                for (i, q) in qs.iter().enumerate() {
                    println!("\n  {}. {}", i + 1, ctx.style.bold(q.display_prompt()));
                    for (oi, opt) in q.display_options().iter().enumerate() {
                        println!("     [{oi}] {opt}");
                    }
                    let raw = prompt_line("  Choice index (or blank to skip): ")?;
                    if !raw.trim().is_empty() {
                        let idx: usize = raw.trim().parse().map_err(|_| {
                            MerakiError::Validation(format!("invalid choice index '{raw}'"))
                        })?;
                        picked.push((q.id.clone(), idx));
                    }
                }
                picked
            } else {
                let mut out = Vec::new();
                for item in answers {
                    for part in item.split(',') {
                        let (qid, idx_s) = part.split_once('=').ok_or_else(|| {
                            MerakiError::Validation(format!("expected QID=CHOICE, got '{part}'"))
                        })?;
                        let idx: usize = idx_s.trim().parse().map_err(|_| {
                            MerakiError::Validation(format!("invalid choice index '{idx_s}'"))
                        })?;
                        out.push((qid.trim().to_string(), idx));
                    }
                }
                out
            };

            let res = ctx.client.submit_assessment_answers(&a.id, &parsed).await?;
            if ctx.cli.json {
                return print_json(&res);
            }
            println!(
                "{} Submitted '{}' (auto score: {:?} / {:?})",
                ctx.style.good("✓"),
                a.title,
                res.auto_score,
                res.total_points
            );
        }
    }
    Ok(())
}

async fn handle_discussions(ctx: &CliContext<'_>, cmd: DiscussionsCmd) -> Result<()> {
    let ds = ctx.load_dataset().await?;
    ctx.note_warnings(&ds);
    match cmd {
        DiscussionsCmd::List => {
            if ctx.cli.json {
                return print_json(&ds.discussions);
            }
            let mut t = ctx.style.table(&["Class", "Title", "Due", "Closed", "ID"]);
            for d in &ds.discussions {
                t.add_row([
                    ds.class_name(&d.class_id).to_string(),
                    d.title.clone(),
                    d.due_date.clone().unwrap_or_else(|| "—".into()),
                    if d.closed.unwrap_or(false) { "yes" } else { "no" }.into(),
                    short_id(&d.id),
                ]);
            }
            println!("{t}");
        }
        DiscussionsCmd::Show { discussion } => {
            let d = resolve_discussion(&ds, &discussion)?;
            if ctx.cli.json {
                return print_json(d);
            }
            ctx.style.section(&d.title);
            ctx.style.kv("Class", ds.class_name(&d.class_id));
            if let Some(p) = &d.prompt {
                println!("\n{p}");
            }
        }
    }
    Ok(())
}

async fn handle_record(ctx: &CliContext<'_>, cmd: RecordCmd) -> Result<()> {
    let ds = ctx.load_dataset().await?;
    ctx.note_warnings(&ds);
    match cmd {
        RecordCmd::Behavior => {
            if ctx.cli.json {
                return print_json(&ds.behavior_notes);
            }
            let mut t = ctx.style.table(&["Date", "Kind", "Reason", "Notes"]);
            for b in &ds.behavior_notes {
                t.add_row([
                    b.date.clone().unwrap_or_else(|| "—".into()),
                    b.kind.clone().unwrap_or_else(|| "note".into()),
                    b.reason.clone().unwrap_or_default(),
                    b.notes.clone().unwrap_or_default(),
                ]);
            }
            println!("{t}");
        }
        RecordCmd::Detentions => {
            if ctx.cli.json {
                return print_json(&ds.detentions);
            }
            let mut t = ctx.style.table(&["Scheduled", "Reason", "Strikes", "Status"]);
            for d in &ds.detentions {
                t.add_row([
                    d.scheduled_date.clone().unwrap_or_else(|| "—".into()),
                    d.reason.clone().unwrap_or_default(),
                    d.strike_count.map(|s| s.to_string()).unwrap_or_default(),
                    d.status.clone().unwrap_or_default(),
                ]);
            }
            println!("{t}");
        }
        RecordCmd::Logins => {
            if ctx.cli.json {
                return print_json(&ds.login_events);
            }
            let mut t = ctx.style.table(&["Signed In At", "ID"]);
            for e in &ds.login_events {
                t.add_row([e.signed_in_at.clone(), short_id(&e.id)]);
            }
            println!("{t}");
        }
        RecordCmd::Activity => {
            if ctx.cli.json {
                return print_json(&ds.activity);
            }
            let mut t = ctx.style.table(&["At", "Kind", "Class", "Title"]);
            for a in &ds.activity {
                t.add_row([
                    a.at.clone().unwrap_or_default(),
                    a.kind.clone().unwrap_or_default(),
                    a.class_name.clone().unwrap_or_default(),
                    a.title.clone().unwrap_or_default(),
                ]);
            }
            println!("{t}");
        }
    }
    Ok(())
}

fn handle_config(ctx: &mut CliContext<'_>, cmd: ConfigCmd) -> Result<()> {
    match cmd {
        ConfigCmd::Show => {
            if ctx.cli.json {
                return print_json(&json!({
                    "config_path": ctx.config_path,
                    "effective_auth_backend": ctx.client.store().backend_name(),
                    "config": ctx.config,
                }));
            }
            ctx.style.section("Configuration");
            ctx.style.kv("Config file", &ctx.config_path.display().to_string());
            ctx.style.kv("auth.backend", &ctx.config.auth.backend.to_string());
            ctx.style.kv("Effective store", ctx.client.store().backend_name());
            ctx.style.kv("endpoints.supabase_url", &ctx.config.endpoints.supabase_url);
            ctx.style.kv("endpoints.app_url", &ctx.config.endpoints.app_url);
            ctx.style.kv("ui.grading_scale", ctx.config.ui.grading_scale.as_str());
            ctx.style.kv("ui.theme", &ctx.config.ui.theme);
            ctx.style.kv("ui.default_tab", &ctx.config.ui.default_tab);
            ctx.style.kv("ui.mouse", &ctx.config.ui.mouse.to_string());
        }
        ConfigCmd::Get { key } => {
            let val = ctx.config.get_key(&key)?;
            if ctx.cli.json {
                return print_json(&json!({ "key": key, "value": val }));
            }
            println!("{val}");
        }
        ConfigCmd::Set { key, value } => {
            ctx.config.set_key(&key, &value)?;
            let saved = ctx.config.save(Some(&ctx.config_path))?;
            if ctx.cli.json {
                return print_json(&json!({ "key": key, "value": value, "saved_to": saved }));
            }
            println!("{} Updated {key} = {value} in {}", ctx.style.good("✓"), saved.display());
        }
        ConfigCmd::Path => {
            if ctx.cli.json {
                return print_json(&json!({ "path": ctx.config_path }));
            }
            println!("{}", ctx.config_path.display());
        }
    }
    Ok(())
}
