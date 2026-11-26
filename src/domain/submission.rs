use chrono::{DateTime, Utc};
use serde_json::{json, Value};

use crate::api::types::{Assignment, AssignmentSubmission, SubmissionAnnotation};

pub const MAX_UPLOAD_BYTES: usize = 25 * 1024 * 1024;

pub fn can_turn_in(assignment: &Assignment, submission: Option<&AssignmentSubmission>) -> bool {
    assignment.submission_mode.as_deref() == Some("online")
        && submission.and_then(|s| s.status.as_deref()) != Some("returned")
}

pub fn safe_file_name(name: &str) -> String {
    let mut mapped = String::with_capacity(name.len());
    let mut in_invalid_run = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
            in_invalid_run = false;
            mapped.push(c);
        } else if !in_invalid_run {
            in_invalid_run = true;
            mapped.push('-');
        }
    }
    let chars: Vec<char> = mapped.chars().collect();
    if chars.len() > 80 {
        chars[chars.len() - 80..].iter().collect()
    } else {
        mapped
    }
}

pub fn submission_storage_path(
    assignment_id: &str,
    student_id: &str,
    file_name: &str,
    now_ms: i64,
) -> String {
    format!(
        "assignments/{assignment_id}/{student_id}/{now_ms}-{}",
        safe_file_name(file_name)
    )
}

pub fn turn_in_problem(
    student_id: Option<&str>,
    is_final: bool,
    body: &str,
    file_size: Option<usize>,
    existing: Option<&AssignmentSubmission>,
) -> Option<&'static str> {
    if student_id.map(str::trim).unwrap_or("").is_empty() {
        return Some("No student record found for this account.");
    }
    let has_existing_file = existing
        .and_then(|e| e.file_upload_id.as_deref())
        .is_some();
    if is_final && body.trim().is_empty() && file_size.is_none() && !has_existing_file {
        return Some("Enter a response or attach a file before turning in.");
    }
    if let Some(sz) = file_size {
        if sz > MAX_UPLOAD_BYTES {
            return Some("Attachment exceeds 25 MiB limit.");
        }
    }
    None
}

#[derive(Debug, Clone)]
pub enum TurnInOp {
    Update { id: String, data: Value },
    Insert { data: Value },
}

pub fn turn_in_write(
    assignment_id: &str,
    student_id: &str,
    existing: Option<&AssignmentSubmission>,
    body: &str,
    file_upload_id: Option<&str>,
    is_final: bool,
    now: DateTime<Utc>,
) -> TurnInOp {
    let status = if is_final { "submitted" } else { "draft" };
    let text = if body.trim().is_empty() {
        Value::Null
    } else {
        Value::String(body.trim().to_string())
    };
    if let Some(ex) = existing {
        let final_status = if ex.status.as_deref() == Some("returned") {
            "returned"
        } else {
            status
        };
        TurnInOp::Update {
            id: ex.id.clone(),
            data: json!({
                "body": text,
                "file_upload_id": file_upload_id,
                "status": final_status,
                "submitted_at": now.to_rfc3339(),
            }),
        }
    } else {
        TurnInOp::Insert {
            data: json!({
                "assignment_id": assignment_id,
                "student_id": student_id,
                "body": text,
                "file_upload_id": file_upload_id,
                "status": status,
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnotationRun {
    pub text: String,
    pub marks: Vec<usize>,
    pub ends: Vec<usize>,
}

/// Splits submission text into highlighted spans matching `meraki-web/src/submission.js`.
pub fn annotation_runs(body: &str, annotations: &[SubmissionAnnotation]) -> Vec<AnnotationRun> {
    let char_len = body.chars().count();
    let byte_at = |char_idx: usize| -> usize {
        body.char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(body.len())
    };

    let mut ranges: Vec<(usize, usize, usize)> = Vec::new();
    for (idx, a) in annotations.iter().enumerate() {
        let excerpt = a.excerpt.as_deref().unwrap_or("");
        let mut start = a.start_offset;
        let mut end = a.end_offset;
        let offsets_fit = match (start, end) {
            (Some(s), Some(e)) if s < e && e <= char_len => {
                let slice = &body[byte_at(s)..byte_at(e)];
                slice.starts_with(excerpt)
            }
            _ => false,
        };
        if !offsets_fit {
            if excerpt.is_empty() {
                continue;
            }
            if let Some(byte_pos) = body.find(excerpt) {
                let cs = body[..byte_pos].chars().count();
                let ce = cs + excerpt.chars().count();
                start = Some(cs);
                end = Some(ce);
            } else {
                continue;
            }
        }
        if let (Some(s), Some(e)) = (start, end) {
            ranges.push((s, e, idx + 1));
        }
    }

    let mut cuts = vec![0usize, char_len];
    for &(s, e, _) in &ranges {
        cuts.push(s);
        cuts.push(e);
    }
    cuts.sort_unstable();
    cuts.dedup();

    let mut runs = Vec::new();
    for win in cuts.windows(2) {
        let from = win[0];
        let to = win[1];
        if from == to {
            continue;
        }
        let text = body[byte_at(from)..byte_at(to)].to_string();
        let marks = ranges
            .iter()
            .filter(|&&(s, e, _)| s <= from && e >= to)
            .map(|&(_, _, n)| n)
            .collect();
        let ends = ranges
            .iter()
            .filter(|&&(_, e, _)| e == to)
            .map(|&(_, _, n)| n)
            .collect();
        runs.push(AnnotationRun { text, marks, ends });
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_filename_and_path() {
        assert_eq!(safe_file_name("my pset #4 (final).pdf"), "my-pset-4-final-.pdf");
        let p = submission_storage_path("a1", "s1", "hw.pdf", 12345);
        assert_eq!(p, "assignments/a1/s1/12345-hw.pdf");
    }

    #[test]
    fn annotation_runs_reanchors_by_excerpt() {
        let anns = vec![SubmissionAnnotation {
            id: "1".into(),
            excerpt: Some("world".into()),
            start_offset: Some(99),
            end_offset: Some(104),
            ..Default::default()
        }];
        let runs = annotation_runs("hello world!", &anns);
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[1].text, "world");
        assert_eq!(runs[1].marks, vec![1]);
        assert_eq!(runs[1].ends, vec![1]);
    }
}
