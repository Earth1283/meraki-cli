use std::collections::{HashMap, HashSet};

use crate::api::types::FullDataset;

const GAP_PENALTY: f64 = 0.6;
const BOUNDARY_BONUS: f64 = 6.0;
const CONSECUTIVE_BONUS: f64 = 4.0;
const PREFIX_BONUS: f64 = 12.0;
const ACRONYM_BONUS: f64 = 20.0;

fn boundary_mask(text: &str) -> Vec<bool> {
    let chars: Vec<char> = text.chars().collect();
    let mut mask = vec![false; chars.len()];
    for i in 0..chars.len() {
        let ch = chars[i];
        if !ch.is_ascii_alphanumeric() {
            continue;
        }
        if i == 0 {
            mask[i] = true;
        } else {
            let prev = chars[i - 1];
            if !prev.is_ascii_alphanumeric()
                || ((prev.is_ascii_lowercase() || prev.is_ascii_digit()) && ch.is_ascii_uppercase())
            {
                mask[i] = true;
            }
        }
    }
    mask
}

fn acronym_of(text: &str) -> String {
    let mask = boundary_mask(text);
    text.chars()
        .enumerate()
        .filter_map(|(i, c)| mask.get(i).copied().unwrap_or(false).then_some(c))
        .collect::<String>()
        .to_ascii_lowercase()
}

/// Port of `scoreText` from `meraki-web/src/palette.js`: rewards acronym matches,
/// word boundaries, consecutive runs, and prefixes; returns `None` when not a subsequence.
pub fn score_text(query: &str, text: &str) -> Option<f64> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Some(0.0);
    }
    if text.is_empty() {
        return None;
    }
    let lower_chars: Vec<char> = text.to_ascii_lowercase().chars().collect();
    let q_chars: Vec<char> = q.chars().collect();

    if q_chars.len() > 1 {
        let acr = acronym_of(text);
        if acr.starts_with(&q) {
            return Some(100.0 + ACRONYM_BONUS - (acr.chars().count() - q_chars.len()) as f64);
        }
    }

    let mask = boundary_mask(text);
    let mut score = 0.0;
    let mut search_from = 0usize;
    let mut last_idx: Option<usize> = None;

    for qc in &q_chars {
        let found = (search_from..lower_chars.len()).find(|&idx| lower_chars[idx] == *qc)?;
        score += 10.0;
        if mask.get(found).copied().unwrap_or(false) {
            score += BOUNDARY_BONUS;
        }
        if let Some(prev) = last_idx {
            let gap = found - prev - 1;
            if gap == 0 {
                score += CONSECUTIVE_BONUS;
            } else {
                score -= gap as f64 * GAP_PENALTY;
            }
        }
        last_idx = Some(found);
        search_from = found + 1;
    }

    let lower_str: String = lower_chars.iter().collect();
    if lower_str.starts_with(&q) {
        score += PREFIX_BONUS;
    }
    score -= lower_chars.len() as f64 * 0.02;
    Some(score)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteAction {
    SwitchTab(usize),
    Refresh,
    ToggleSidebar,
    OpenCompose,
    OpenCheckin,
    OpenPortfolio,
    OpenReminder,
    OpenWhatIf,
    OpenTurnInSelected,
    OpenHelp,
    CycleTheme,
    ToggleScale,
    OpenRepl,
    Logout,
    Quit,
    SelectClass(String),
    SelectAssignment(String),
    SelectAnnouncement(String),
    SelectMessagePartner(String),
    SelectAssessment(String),
    SelectFile(String),
}

#[derive(Debug, Clone)]
pub struct PaletteEntry {
    pub id: String,
    pub category: &'static str,
    pub label: String,
    pub detail: String,
    pub action: PaletteAction,
}

pub fn build_palette_entries(ds: Option<&FullDataset>) -> Vec<PaletteEntry> {
    let mut entries = vec![
        PaletteEntry {
            id: "cmd:refresh".into(),
            category: "Action",
            label: "Refresh data from Meraki".into(),
            detail: "r".into(),
            action: PaletteAction::Refresh,
        },
        PaletteEntry {
            id: "cmd:compose".into(),
            category: "Action",
            label: "Compose new message".into(),
            detail: "n".into(),
            action: PaletteAction::OpenCompose,
        },
        PaletteEntry {
            id: "cmd:checkin".into(),
            category: "Action",
            label: "New mood check-in".into(),
            detail: "".into(),
            action: PaletteAction::OpenCheckin,
        },
        PaletteEntry {
            id: "cmd:portfolio".into(),
            category: "Action",
            label: "Add portfolio artifact".into(),
            detail: "".into(),
            action: PaletteAction::OpenPortfolio,
        },
        PaletteEntry {
            id: "cmd:reminder".into(),
            category: "Action",
            label: "Add personal calendar reminder".into(),
            detail: "".into(),
            action: PaletteAction::OpenReminder,
        },
        PaletteEntry {
            id: "cmd:whatif".into(),
            category: "Action",
            label: "Open What-If grade simulator".into(),
            detail: "w".into(),
            action: PaletteAction::OpenWhatIf,
        },
        PaletteEntry {
            id: "cmd:turnin".into(),
            category: "Action",
            label: "Turn in / draft selected assignment".into(),
            detail: "s".into(),
            action: PaletteAction::OpenTurnInSelected,
        },
        PaletteEntry {
            id: "cmd:repl".into(),
            category: "Action",
            label: "Open : REPL command bar".into(),
            detail: ":".into(),
            action: PaletteAction::OpenRepl,
        },
        PaletteEntry {
            id: "cmd:sidebar".into(),
            category: "View",
            label: "Toggle sidebar".into(),
            detail: "b".into(),
            action: PaletteAction::ToggleSidebar,
        },
        PaletteEntry {
            id: "cmd:theme".into(),
            category: "View",
            label: "Cycle theme (default / paper / mono)".into(),
            detail: "".into(),
            action: PaletteAction::CycleTheme,
        },
        PaletteEntry {
            id: "cmd:scale".into(),
            category: "View",
            label: "Toggle grading scale (standard / legacy)".into(),
            detail: "".into(),
            action: PaletteAction::ToggleScale,
        },
        PaletteEntry {
            id: "cmd:help".into(),
            category: "View",
            label: "Show keyboard & mouse shortcuts".into(),
            detail: "?".into(),
            action: PaletteAction::OpenHelp,
        },
        PaletteEntry {
            id: "cmd:logout".into(),
            category: "Auth",
            label: "Sign out".into(),
            detail: "".into(),
            action: PaletteAction::Logout,
        },
        PaletteEntry {
            id: "cmd:quit".into(),
            category: "App",
            label: "Quit meraki-cli".into(),
            detail: "q".into(),
            action: PaletteAction::Quit,
        },
    ];

    let tab_names = [
        "Overview",
        "Classes",
        "Assignments",
        "Grades & Analytics",
        "Calendar",
        "Announcements",
        "Messages",
        "Check-ins",
        "Portfolio",
        "Files & Quizzes",
        "My Record",
    ];
    for (idx, name) in tab_names.iter().enumerate() {
        entries.push(PaletteEntry {
            id: format!("tab:{idx}"),
            category: "Go to",
            label: format!("Go to {name}"),
            detail: if idx < 9 { (idx + 1).to_string() } else { String::new() },
            action: PaletteAction::SwitchTab(idx),
        });
    }

    if let Some(ds) = ds {
        for c in &ds.classes {
            entries.push(PaletteEntry {
                id: format!("class:{}", c.id),
                category: "Class",
                label: c.name.clone(),
                detail: c.teacher_name.clone().unwrap_or_default(),
                action: PaletteAction::SelectClass(c.id.clone()),
            });
        }
        for a in &ds.assignments {
            entries.push(PaletteEntry {
                id: format!("assign:{}", a.id),
                category: "Assignment",
                label: a.title.clone(),
                detail: format!(
                    "{} · {}",
                    ds.class_name(&a.class_id),
                    a.due_date.as_deref().unwrap_or("no due")
                ),
                action: PaletteAction::SelectAssignment(a.id.clone()),
            });
        }
        for ann in &ds.announcements {
            entries.push(PaletteEntry {
                id: format!("ann:{}", ann.id),
                category: "Announcement",
                label: ann.title.clone(),
                detail: ann.created_at.chars().take(10).collect(),
                action: PaletteAction::SelectAnnouncement(ann.id.clone()),
            });
        }
        let mut seen_partners = HashSet::new();
        for m in &ds.messages {
            let pid = if m.sender_id == ds.own_user_id {
                &m.recipient_id
            } else {
                &m.sender_id
            };
            if seen_partners.insert(pid.clone()) {
                entries.push(PaletteEntry {
                    id: format!("msg:{pid}"),
                    category: "Message",
                    label: ds.participant_name(pid),
                    detail: m.subject.clone().unwrap_or_default(),
                    action: PaletteAction::SelectMessagePartner(pid.clone()),
                });
            }
        }
        for q in &ds.assessments {
            entries.push(PaletteEntry {
                id: format!("quiz:{}", q.id),
                category: "Quiz",
                label: q.title.clone(),
                detail: ds.class_name(&q.class_id).to_string(),
                action: PaletteAction::SelectAssessment(q.id.clone()),
            });
        }
        for f in &ds.file_uploads {
            entries.push(PaletteEntry {
                id: format!("file:{}", f.id),
                category: "File",
                label: f.file_name.clone(),
                detail: f
                    .class_id
                    .as_deref()
                    .map(|id| ds.class_name(id))
                    .unwrap_or("")
                    .to_string(),
                action: PaletteAction::SelectFile(f.id.clone()),
            });
        }
    }

    entries
}

pub fn search_entries<'a>(
    query: &str,
    entries: &'a [PaletteEntry],
    recent_ids: &[String],
    limit: usize,
) -> Vec<&'a PaletteEntry> {
    let q = query.trim();
    if q.is_empty() {
        let by_id: HashMap<&str, &PaletteEntry> =
            entries.iter().map(|e| (e.id.as_str(), e)).collect();
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for id in recent_ids {
            if let Some(&e) = by_id.get(id.as_str()) {
                if seen.insert(e.id.as_str()) {
                    out.push(e);
                    if out.len() >= limit {
                        return out;
                    }
                }
            }
        }
        for e in entries {
            if seen.insert(e.id.as_str()) {
                out.push(e);
                if out.len() >= limit {
                    break;
                }
            }
        }
        return out;
    }

    let recency: HashMap<&str, usize> = recent_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();

    let mut scored: Vec<(f64, usize, &PaletteEntry)> = entries
        .iter()
        .filter_map(|e| {
            let s1 = score_text(q, &e.label);
            let s2 = score_text(q, &format!("{} {}", e.category, e.detail)).map(|v| v * 0.75);
            let best = match (s1, s2) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (Some(a), None) | (None, Some(a)) => Some(a),
                (None, None) => None,
            }?;
            let r_rank = recency.get(e.id.as_str()).copied().unwrap_or(usize::MAX);
            Some((best, r_rank, e))
        })
        .collect();

    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.cmp(&b.1))
    });
    scored.into_iter().take(limit).map(|(_, _, e)| e).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acronym_and_subsequence_scoring() {
        let s_acr = score_text("gtc", "Go to Classes").unwrap();
        let s_weak = score_text("gtc", "Get the long chocolate cake").unwrap();
        assert!(s_acr > s_weak);
        assert!(score_text("xyz", "Go to Classes").is_none());
    }
}
