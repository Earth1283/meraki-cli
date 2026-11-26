pub mod handlers;
pub mod output;

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

use crate::config::AuthBackend;

#[derive(Debug, Parser)]
#[command(
    name = "meraki",
    version,
    about = "Native Rust CLI, REPL, and Ratatui TUI for Meraki Education",
    long_about = "Fast, terminal-native Meraki Education client with full read/write access, configurable auth storage, an interactive REPL, and a full Ratatui TUI."
)]
pub struct MerakiCli {
    /// Emit machine-readable JSON instead of formatted tables
    #[arg(long, global = true)]
    pub json: bool,

    /// Disable ANSI color output
    #[arg(long, global = true)]
    pub no_color: bool,

    /// Override auth storage backend (keyring, encrypted-file, plain-file, env)
    #[arg(long, global = true, value_name = "BACKEND")]
    pub auth_store: Option<AuthBackend>,

    /// Path to config.toml (overrides XDG default and MERAKI_CONFIG)
    #[arg(long, global = true, value_name = "PATH")]
    pub config: Option<PathBuf>,

    /// Suppress non-essential status messages
    #[arg(short, long, global = true)]
    pub quiet: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Launch the interactive Ratatui TUI (default when no subcommand is given)
    Tui,
    /// Start an interactive line-oriented REPL
    Repl,
    /// Manage authentication, sessions, and 2FA/TOTP
    Auth {
        #[command(subcommand)]
        cmd: AuthCmd,
    },
    /// Show student dashboard overview (upcoming due work, grades, unread count)
    Overview,
    /// View enrolled classes and rosters
    Classes {
        #[command(subcommand)]
        cmd: ClassesCmd,
    },
    /// View, draft, and turn in assignments
    Assignments {
        #[command(subcommand)]
        cmd: AssignmentsCmd,
    },
    /// View grades, GPA, analytics, what-if projections, and report cards
    Grades {
        #[command(subcommand)]
        cmd: GradesCmd,
    },
    /// Read, send, and mark messages as read
    Messages {
        #[command(subcommand)]
        cmd: MessagesCmd,
    },
    /// View school and class announcements
    Announcements {
        #[command(subcommand)]
        cmd: AnnouncementsCmd,
    },
    /// View school calendar and manage personal local reminders
    Calendar {
        #[command(subcommand)]
        cmd: CalendarCmd,
    },
    /// View attendance records
    Attendance {
        #[command(subcommand)]
        cmd: AttendanceCmd,
    },
    /// View and submit mood check-ins
    Checkins {
        #[command(subcommand)]
        cmd: CheckinsCmd,
    },
    /// View, add, and remove portfolio artifacts
    Portfolio {
        #[command(subcommand)]
        cmd: PortfolioCmd,
    },
    /// List and download class files
    Files {
        #[command(subcommand)]
        cmd: FilesCmd,
    },
    /// View and take online quizzes/assessments
    Quizzes {
        #[command(subcommand)]
        cmd: QuizzesCmd,
    },
    /// View class discussion prompts
    Discussions {
        #[command(subcommand)]
        cmd: DiscussionsCmd,
    },
    /// View permanent record (behavior notes, detentions, login history, activity feed)
    Record {
        #[command(subcommand)]
        cmd: RecordCmd,
    },
    /// View and update configuration
    Config {
        #[command(subcommand)]
        cmd: ConfigCmd,
    },
}

#[derive(Debug, Subcommand)]
pub enum AuthCmd {
    /// Sign in with email/username, password, and optional 2FA code
    Login {
        #[arg(short, long)]
        email: Option<String>,
        /// Skip inserting a row into login_events
        #[arg(long)]
        invisible: bool,
    },
    /// Sign out (global revocation by default, or --local only)
    Logout {
        #[arg(long)]
        local: bool,
    },
    /// Show current session status and active auth storage backend
    Status,
    /// Force-refresh the access token using the stored refresh token
    Refresh,
    /// Manage TOTP two-factor authentication
    Mfa {
        #[command(subcommand)]
        cmd: MfaCmd,
    },
}

#[derive(Debug, Subcommand)]
pub enum MfaCmd {
    /// Show whether a TOTP authenticator is enabled and backup codes remaining
    Status,
    /// Begin TOTP enrollment (outputs factor ID, secret, and SVG QR)
    Enroll,
    /// Confirm TOTP enrollment with a 6-digit code
    Confirm {
        factor_id: String,
        code: String,
    },
    /// Generate 8 new single-use backup codes (replaces existing set)
    BackupCodes,
    /// Disable TOTP two-factor authentication with a current 6-digit code
    Disable {
        code: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum ClassesCmd {
    /// List enrolled classes
    List,
    /// Show details for a class (by ID, prefix, or name)
    Show { class: String },
    /// Show student roster for a class
    Roster { class: String },
}

#[derive(Debug, Subcommand)]
pub enum AssignmentsCmd {
    /// List assignments
    List {
        #[arg(long)]
        class: Option<String>,
        #[arg(long)]
        pending: bool,
        #[arg(long)]
        overdue: bool,
    },
    /// Show assignment details, submission status, and annotations
    Show { assignment: String },
    /// Turn in or save a draft for an online assignment
    Submit(SubmitArgs),
    /// Manage local and cloud assignment drafts
    Draft {
        #[command(subcommand)]
        cmd: DraftCmd,
    },
    /// Show teacher annotations on a submission
    Annotations { submission_id: String },
    /// Show rubric and scoring for an assignment
    Rubric { assignment: String },
}

#[derive(Debug, Args)]
pub struct SubmitArgs {
    pub assignment: String,
    #[arg(long)]
    pub body: Option<String>,
    #[arg(long)]
    pub file: Option<PathBuf>,
    #[arg(long)]
    pub editor: bool,
    #[arg(long)]
    pub draft: bool,
    #[arg(short = 'y', long)]
    pub yes: bool,
}

#[derive(Debug, Subcommand)]
pub enum DraftCmd {
    /// List saved local drafts
    List,
    /// Save a local and/or cloud draft for an assignment
    Save {
        assignment: String,
        #[arg(long)]
        body: Option<String>,
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(long)]
        editor: bool,
        #[arg(long)]
        cloud: bool,
    },
    /// Discard a saved local draft
    Discard { assignment: String },
}

#[derive(Debug, Subcommand)]
pub enum GradesCmd {
    /// List grades
    List {
        #[arg(long)]
        class: Option<String>,
    },
    /// Show overall grade percentage and unweighted GPA
    Gpa {
        #[arg(long)]
        scale: Option<String>,
    },
    /// Show detailed class analytics and target grade projection
    Analytics {
        class: String,
        #[arg(long, default_value_t = 90.0)]
        target: f64,
    },
    /// Run a what-if grade simulation for a class
    Whatif {
        class: String,
        /// Score overrides as ASSIGNMENT=POINTS (repeatable)
        #[arg(long = "score", value_name = "ASSIGNMENT=POINTS")]
        scores: Vec<String>,
        /// Optional extra hypothetical assignment as EARNED/POSSIBLE
        #[arg(long)]
        extra: Option<String>,
    },
    /// List published report cards
    ReportCards,
}

#[derive(Debug, Subcommand)]
pub enum MessagesCmd {
    /// List inbox messages
    List {
        #[arg(long)]
        unread: bool,
        #[arg(long)]
        threads: bool,
    },
    /// View a conversation thread with a participant
    Thread { partner: String },
    /// Send a message
    Send {
        #[arg(long)]
        to: String,
        #[arg(long, default_value = "")]
        subject: String,
        #[arg(long)]
        body: Option<String>,
        #[arg(long)]
        editor: bool,
        #[arg(long)]
        no_notify: bool,
    },
    /// Mark a message ID or all unread messages from a partner as read
    Read { target: String },
    /// List available message contacts
    Contacts,
}

#[derive(Debug, Subcommand)]
pub enum AnnouncementsCmd {
    List,
    Show { announcement: String },
}

#[derive(Debug, Subcommand)]
pub enum CalendarCmd {
    /// List calendar events (optionally filtered by YYYY-MM)
    List {
        #[arg(long)]
        month: Option<String>,
    },
    /// Manage local personal reminders
    Reminders {
        #[command(subcommand)]
        cmd: RemindersCmd,
    },
}

#[derive(Debug, Subcommand)]
pub enum RemindersCmd {
    List,
    Add {
        title: String,
        #[arg(long)]
        date: String,
        #[arg(long)]
        note: Option<String>,
    },
    Rm { id: String },
}

#[derive(Debug, Subcommand)]
pub enum AttendanceCmd {
    List {
        #[arg(long)]
        class: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum CheckinsCmd {
    List,
    Add {
        #[arg(long)]
        mood: i32,
        #[arg(long)]
        note: Option<String>,
        #[arg(long)]
        date: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum PortfolioCmd {
    List,
    Add {
        #[arg(long)]
        title: String,
        #[arg(long)]
        link: Option<String>,
        #[arg(long)]
        desc: Option<String>,
    },
    Rm { item: String },
}

#[derive(Debug, Subcommand)]
pub enum FilesCmd {
    List {
        #[arg(long)]
        class: Option<String>,
    },
    Download {
        file: String,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
pub enum QuizzesCmd {
    List,
    Show { quiz: String },
    Questions { quiz: String },
    Submit {
        quiz: String,
        /// Comma-separated or repeated QID=CHOICE_INDEX answers
        #[arg(long = "answer", value_name = "QID=CHOICE")]
        answers: Vec<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum DiscussionsCmd {
    List,
    Show { discussion: String },
}

#[derive(Debug, Subcommand)]
pub enum RecordCmd {
    Behavior,
    Detentions,
    Logins,
    Activity,
}

#[derive(Debug, Subcommand)]
pub enum ConfigCmd {
    /// Print effective configuration and storage paths
    Show,
    /// Get a single config key (e.g. auth.backend, ui.grading_scale)
    Get { key: String },
    /// Set and save a config key
    Set { key: String, value: String },
    /// Print config file path
    Path,
}
