use std::io::{self, IsTerminal, Write};
use std::process::Command;

use comfy_table::{presets::UTF8_HORIZONTAL_ONLY, Attribute, Cell, Color, ContentArrangement, Table};
use serde::Serialize;

use crate::api::types::*;
use crate::error::{MerakiError, Result};

#[derive(Debug, Clone, Copy)]
pub struct CliStyle {
    pub color: bool,
}

impl CliStyle {
    pub fn detect(no_color_flag: bool) -> Self {
        let env_no_color = std::env::var_os("NO_COLOR").is_some();
        Self {
            color: !no_color_flag && !env_no_color && io::stdout().is_terminal(),
        }
    }

    fn paint(&self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    pub fn bold(&self, text: &str) -> String {
        self.paint("1", text)
    }

    pub fn dim(&self, text: &str) -> String {
        self.paint("38;5;244", text)
    }

    pub fn accent(&self, text: &str) -> String {
        self.paint("1;38;5;111", text)
    }

    pub fn good(&self, text: &str) -> String {
        self.paint("38;5;78", text)
    }

    pub fn warn(&self, text: &str) -> String {
        self.paint("38;5;221", text)
    }

    pub fn bad(&self, text: &str) -> String {
        self.paint("38;5;203", text)
    }

    pub fn pct(&self, value: f64) -> String {
        let s = format!("{value:.1}%");
        if value >= 87.0 {
            self.good(&s)
        } else if value >= 73.0 {
            self.warn(&s)
        } else {
            self.bad(&s)
        }
    }

    pub fn bar(&self, pct: f64, width: usize) -> String {
        let clamped = pct.clamp(0.0, 100.0);
        let filled = ((clamped / 100.0) * width as f64).round() as usize;
        let empty = width.saturating_sub(filled);
        let bar_fill = "━".repeat(filled);
        let bar_rest = "─".repeat(empty);
        let styled_fill = if pct >= 87.0 {
            self.good(&bar_fill)
        } else if pct >= 73.0 {
            self.warn(&bar_fill)
        } else {
            self.bad(&bar_fill)
        };
        format!("{styled_fill}{}", self.dim(&bar_rest))
    }

    pub fn section(&self, title: &str) {
        println!("\n{}", self.accent(title));
        println!("{}", self.dim(&"─".repeat(title.chars().count().max(24))));
    }

    pub fn kv(&self, key: &str, value: &str) {
        println!("  {:<18} {}", self.dim(key), value);
    }

    pub fn table(&self, headers: &[&str]) -> Table {
        let mut table = Table::new();
        table
            .load_preset(UTF8_HORIZONTAL_ONLY)
            .set_content_arrangement(ContentArrangement::Dynamic);
        let header_cells: Vec<Cell> = headers
            .iter()
            .map(|h| {
                let mut c = Cell::new(*h).add_attribute(Attribute::Bold);
                if self.color {
                    c = c.fg(Color::Grey);
                }
                c
            })
            .collect();
        table.set_header(header_cells);
        table
    }
}

pub fn make_table(headers: &[&str]) -> Table {
    CliStyle { color: false }.table(headers)
}

pub fn print_json<T: Serialize>(value: &T) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

pub fn short_id(id: &str) -> String {
    id.chars().take(8).collect()
}

pub fn prompt_line(prompt: &str) -> Result<String> {
    print!("{prompt}");
    io::stdout().flush()?;
    let mut buf = String::new();
    io::stdin().read_line(&mut buf)?;
    Ok(buf.trim_end_matches(&['\r', '\n'][..]).to_string())
}

pub fn prompt_password(prompt: &str) -> Result<String> {
    rpassword::prompt_password(prompt).map_err(MerakiError::Io)
}

pub fn confirm(prompt: &str) -> Result<bool> {
    let ans = prompt_line(&format!("{prompt} [y/N]: "))?;
    Ok(matches!(
        ans.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

pub fn open_in_editor(initial: &str) -> Result<String> {
    let dir = std::env::temp_dir();
    let path = dir.join(format!("meraki-edit-{}.txt", chrono::Utc::now().timestamp_millis()));
    std::fs::write(&path, initial)?;

    let editor = std::env::var("VISUAL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("EDITOR").ok().filter(|s| !s.trim().is_empty()))
        .unwrap_or_else(|| "vi".to_string());

    let parts = shell_words::split(&editor)
        .map_err(|e| MerakiError::Config(format!("invalid $EDITOR command: {e}")))?;
    let (bin, args) = parts
        .split_first()
        .ok_or_else(|| MerakiError::Config("empty $EDITOR command".to_string()))?;

    let status = Command::new(bin).args(args).arg(&path).status()?;
    let content = std::fs::read_to_string(&path).unwrap_or_default();
    let _ = std::fs::remove_file(&path);
    if !status.success() {
        return Err(MerakiError::Validation(format!(
            "editor exited with status {status}"
        )));
    }
    Ok(content)
}

pub fn resolve_by_query<'a, T, FId, FTitle>(
    items: &'a [T],
    query: &str,
    kind: &str,
    get_id: FId,
    get_title: FTitle,
) -> Result<&'a T>
where
    FId: Fn(&T) -> &str,
    FTitle: Fn(&T) -> &str,
{
    let q = query.trim();
    if q.is_empty() {
        return Err(MerakiError::Validation(format!("empty {kind} query")));
    }
    if let Some(m) = items.iter().find(|it| get_id(it) == q) {
        return Ok(m);
    }
    let q_low = q.to_ascii_lowercase();
    let id_prefix: Vec<&T> = items
        .iter()
        .filter(|it| get_id(it).to_ascii_lowercase().starts_with(&q_low))
        .collect();
    if id_prefix.len() == 1 {
        return Ok(id_prefix[0]);
    }
    if let Some(exact) = items
        .iter()
        .find(|it| get_title(it).to_ascii_lowercase() == q_low)
    {
        return Ok(exact);
    }
    let contains: Vec<&T> = items
        .iter()
        .filter(|it| get_title(it).to_ascii_lowercase().contains(&q_low))
        .collect();
    match contains.len() {
        1 => Ok(contains[0]),
        0 => Err(MerakiError::Validation(format!(
            "no {kind} matching '{query}'"
        ))),
        _ => {
            let matches: Vec<String> = contains
                .iter()
                .take(5)
                .map(|it| format!("{} ({})", get_title(it), short_id(get_id(it))))
                .collect();
            Err(MerakiError::Validation(format!(
                "ambiguous {kind} '{query}', matches: {}",
                matches.join(", ")
            )))
        }
    }
}

pub fn resolve_class<'a>(ds: &'a FullDataset, query: &str) -> Result<&'a ClassInfo> {
    resolve_by_query(&ds.classes, query, "class", |c| &c.id, |c| &c.name)
}

pub fn resolve_assignment<'a>(ds: &'a FullDataset, query: &str) -> Result<&'a Assignment> {
    resolve_by_query(
        &ds.assignments,
        query,
        "assignment",
        |a| &a.id,
        |a| &a.title,
    )
}

pub fn resolve_assessment<'a>(ds: &'a FullDataset, query: &str) -> Result<&'a Assessment> {
    resolve_by_query(
        &ds.assessments,
        query,
        "quiz",
        |a| &a.id,
        |a| &a.title,
    )
}

pub fn resolve_file<'a>(ds: &'a FullDataset, query: &str) -> Result<&'a FileUpload> {
    resolve_by_query(
        &ds.file_uploads,
        query,
        "file",
        |f| &f.id,
        |f| f.title.as_deref().unwrap_or(&f.file_name),
    )
}

pub fn resolve_portfolio<'a>(ds: &'a FullDataset, query: &str) -> Result<&'a PortfolioItem> {
    resolve_by_query(
        &ds.portfolio,
        query,
        "portfolio item",
        |p| &p.id,
        |p| &p.title,
    )
}

pub fn resolve_announcement<'a>(ds: &'a FullDataset, query: &str) -> Result<&'a Announcement> {
    resolve_by_query(
        &ds.announcements,
        query,
        "announcement",
        |a| &a.id,
        |a| &a.title,
    )
}

pub fn resolve_discussion<'a>(ds: &'a FullDataset, query: &str) -> Result<&'a Discussion> {
    resolve_by_query(
        &ds.discussions,
        query,
        "discussion",
        |d| &d.id,
        |d| &d.title,
    )
}

pub fn resolve_recipient_id(ds: &FullDataset, query: &str) -> Result<(String, String)> {
    let q = query.trim();
    if q.eq_ignore_ascii_case("me") || q.eq_ignore_ascii_case("myself") {
        return Ok((ds.own_user_id.clone(), "Myself".to_string()));
    }
    if let Ok(c) = resolve_by_query(
        &ds.message_contacts,
        q,
        "contact",
        |c| &c.id,
        |c| &c.full_name,
    ) {
        return Ok((c.id.clone(), c.full_name.clone()));
    }
    if let Ok(p) = resolve_by_query(
        &ds.message_names,
        q,
        "participant",
        |p| &p.id,
        |p| &p.full_name,
    ) {
        return Ok((p.id.clone(), p.full_name.clone()));
    }
    if let Some(cl) = ds.classes.iter().find(|c| {
        c.teacher_name
            .as_deref()
            .map(|n| n.to_ascii_lowercase().contains(&q.to_ascii_lowercase()))
            .unwrap_or(false)
            || c.teacher_id.as_deref() == Some(q)
    }) {
        if let Some(tid) = &cl.teacher_id {
            return Ok((
                tid.clone(),
                cl.teacher_name.clone().unwrap_or_else(|| tid.clone()),
            ));
        }
    }
    Err(MerakiError::Validation(format!(
        "no recipient matching '{query}' (check `meraki messages contacts`)"
    )))
}
