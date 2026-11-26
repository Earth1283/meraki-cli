pub const REPL_COMMANDS: &[(&str, &str)] = &[
    ("help", "Show REPL commands and syntax"),
    ("overview", "Show dashboard summary"),
    ("classes", "List enrolled classes"),
    ("assignments [class]", "List assignments (optionally filtered by class)"),
    ("submit <assignment> --body <text> [--file <path>] [--draft]", "Turn in or draft an assignment"),
    ("draft save <assignment> --body <text> [--cloud]", "Save a local/cloud draft"),
    ("draft list", "List local drafts"),
    ("grades [class]", "List grades"),
    ("gpa [standard|legacy]", "Show overall percentage & unweighted GPA"),
    ("whatif <class> <assign>=<pts>...", "Simulate grade impact"),
    ("msg list", "List recent messages"),
    ("msg send <to> <subject> <body>", "Send a message"),
    ("msg read <id_or_partner>", "Mark message or thread as read"),
    ("checkin <1-5> [note]", "Submit a mood check-in"),
    ("portfolio list", "List portfolio items"),
    ("portfolio add <title> [link] [desc]", "Add a portfolio artifact"),
    ("portfolio rm <id_or_title>", "Delete a portfolio item"),
    ("reminder list", "List personal reminders"),
    ("reminder add <YYYY-MM-DD> <title> [note]", "Add a personal calendar reminder"),
    ("reminder rm <id>", "Delete a personal reminder"),
    ("files [class]", "List class files"),
    ("download <file> [out_path]", "Download a class file"),
    ("config get <key>", "Read config key"),
    ("config set <key> <value>", "Update and save config key"),
    ("auth status", "Show session & auth store status"),
    ("auth logout", "Sign out"),
    ("goto <tab>", "TUI: jump to tab (overview, classes, assignments, grades, calendar, announcements, messages, checkins, portfolio, files, record)"),
    ("filter <text>", "TUI: filter current view"),
    ("clear", "TUI: clear active filter / REPL drawer"),
    ("refresh", "Refresh data from Meraki"),
    ("theme <default|paper|mono>", "Switch TUI theme"),
    ("scale <standard|legacy>", "Switch grading scale"),
    ("q", "Quit"),
    ("quit", "Quit"),
];

pub fn complete_command(prefix: &str, extra_names: &[String]) -> Vec<String> {
    let p = prefix.trim();
    if !p.contains(' ') {
        let low = p.to_ascii_lowercase();
        return REPL_COMMANDS
            .iter()
            .map(|(cmd, _)| cmd.split_whitespace().next().unwrap_or("").to_string())
            .filter(|name| name.starts_with(&low))
            .collect();
    }
    let last = p.rsplit(' ').next().unwrap_or("").to_ascii_lowercase();
    extra_names
        .iter()
        .filter(|n| n.to_ascii_lowercase().contains(&last))
        .take(8)
        .cloned()
        .collect()
}
