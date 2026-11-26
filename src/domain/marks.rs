use crate::api::types::MarkDef;

pub fn default_marks() -> Vec<MarkDef> {
    vec![
        MarkDef {
            code: "M".to_string(),
            label: Some("Missing".to_string()),
            behavior: "zero".to_string(),
            value: None,
        },
        MarkDef {
            code: "EX".to_string(),
            label: Some("Exempt / excused".to_string()),
            behavior: "exclude".to_string(),
            value: None,
        },
        MarkDef {
            code: "INC".to_string(),
            label: Some("Incomplete".to_string()),
            behavior: "exclude".to_string(),
            value: None,
        },
        MarkDef {
            code: "L".to_string(),
            label: Some("Late (half credit)".to_string()),
            behavior: "value".to_string(),
            value: Some(50.0),
        },
    ]
}

/// Extracts `MARK:<code>` at the start of a grade comment (uppercased), matching `meraki-web/src/marks.js`.
pub fn mark_code(comment: Option<&str>) -> Option<String> {
    let trimmed = comment?.trim();
    let rest = trimmed.strip_prefix("MARK:")?;
    let code: String = rest
        .chars()
        .take(6)
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '+' || *c == '-')
        .collect();
    if code.is_empty() {
        None
    } else {
        Some(code.to_ascii_uppercase())
    }
}

pub fn find_mark<'a>(code: Option<&str>, marks: &'a [MarkDef]) -> Option<&'a MarkDef> {
    let c = code?;
    marks.iter().find(|m| m.code.eq_ignore_ascii_case(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mark_codes() {
        assert_eq!(mark_code(Some("MARK:ex excused")), Some("EX".to_string()));
        assert_eq!(mark_code(Some("  MARK:M")), Some("M".to_string()));
        assert_eq!(mark_code(Some("Great job")), None);
        assert_eq!(mark_code(None), None);
    }
}
