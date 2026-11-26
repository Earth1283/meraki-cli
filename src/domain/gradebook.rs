use std::collections::HashMap;

use serde_json::Value;

use crate::api::types::{CategoryWeight, Grade, MarkDef};
use crate::domain::marks::{default_marks, find_mark};

pub const EXTRA_CREDIT: &str = "Extra credit";

pub fn default_categories() -> Vec<CategoryWeight> {
    vec![
        CategoryWeight {
            name: "Homework".to_string(),
            weight: 20.0,
        },
        CategoryWeight {
            name: "Quiz".to_string(),
            weight: 20.0,
        },
        CategoryWeight {
            name: "Test".to_string(),
            weight: 40.0,
        },
        CategoryWeight {
            name: "Project".to_string(),
            weight: 15.0,
        },
        CategoryWeight {
            name: "Participation".to_string(),
            weight: 5.0,
        },
    ]
}

#[derive(Debug, Clone)]
pub struct GradeSetup {
    pub weighted: bool,
    pub categories: Vec<CategoryWeight>,
    pub marks: Vec<MarkDef>,
}

pub fn grade_setup(weights: Option<&Value>) -> GradeSetup {
    let obj = weights.and_then(|v| v.as_object());
    let weighted = obj
        .and_then(|m| m.get("mode"))
        .and_then(|v| v.as_str())
        == Some("weighted");

    let categories = obj
        .and_then(|m| m.get("categories"))
        .and_then(|v| serde_json::from_value::<Vec<CategoryWeight>>(v.clone()).ok())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(default_categories);

    let marks = obj
        .and_then(|m| m.get("marks"))
        .and_then(|v| serde_json::from_value::<Vec<MarkDef>>(v.clone()).ok())
        .unwrap_or_else(default_marks);

    GradeSetup {
        weighted,
        categories,
        marks,
    }
}

pub fn is_extra_credit(category: Option<&str>) -> bool {
    category
        .unwrap_or_default()
        .trim()
        .eq_ignore_ascii_case(EXTRA_CREDIT)
}

#[derive(Debug, Clone)]
pub struct GradeEntry {
    pub category: String,
    pub points_possible: f64,
    pub points_earned: Option<f64>,
    pub mark_code: Option<String>,
}

pub fn counted_points(entry: &GradeEntry, marks: &[MarkDef]) -> Option<f64> {
    if let Some(mark) = find_mark(entry.mark_code.as_deref(), marks) {
        match mark.behavior.as_str() {
            "exclude" => return None,
            "zero" => return Some(0.0),
            "value" => return Some((mark.value.unwrap_or(0.0) / 100.0) * entry.points_possible),
            _ => {}
        }
    }
    entry.points_earned
}

pub fn class_percent(entries: &[GradeEntry], setup: &GradeSetup) -> Option<f64> {
    let mut groups: HashMap<String, (f64, f64)> = HashMap::new();
    let mut bonus_earned = 0.0;
    let mut bonus_possible = 0.0;

    for entry in entries {
        let Some(earned) = counted_points(entry, &setup.marks) else {
            continue;
        };
        if is_extra_credit(Some(&entry.category)) {
            bonus_earned += earned;
            bonus_possible += entry.points_possible;
            continue;
        }
        let key = if setup.weighted {
            entry.category.clone()
        } else {
            "__ALL__".to_string()
        };
        let slot = groups.entry(key).or_insert((0.0, 0.0));
        slot.0 += earned;
        slot.1 += entry.points_possible;
    }

    let only_bonus = if bonus_earned != 0.0 && bonus_possible != 0.0 {
        Some(100.0)
    } else {
        None
    };

    if !setup.weighted {
        return match groups.get("__ALL__") {
            Some(&(earned, possible)) if possible > 0.0 => {
                Some(((earned + bonus_earned) / possible) * 100.0)
            }
            _ => only_bonus,
        };
    }

    let mut weighted = 0.0;
    let mut total_weight = 0.0;
    for cat in &setup.categories {
        if let Some(&(earned, possible)) = groups.get(&cat.name) {
            if possible > 0.0 {
                weighted += (earned / possible) * 100.0 * cat.weight;
                total_weight += cat.weight;
            }
        }
    }

    let (other_earned, other_possible) = groups
        .iter()
        .filter(|(name, _)| !setup.categories.iter().any(|c| &c.name == *name))
        .fold((0.0, 0.0), |(ae, ap), (_, &(e, p))| (ae + e, ap + p));
    if other_possible > 0.0 {
        let leftover = (100.0 - total_weight).max(0.0);
        if leftover > 0.0 {
            weighted += (other_earned / other_possible) * 100.0 * leftover;
            total_weight += leftover;
        }
    }

    if total_weight == 0.0 {
        return only_bonus;
    }

    let all_possible: f64 = groups.values().map(|(_, p)| *p).sum();
    let bonus_on_own = if bonus_possible > 0.0 {
        (bonus_earned / bonus_possible) * 100.0
    } else {
        0.0
    };
    let bonus_add = if all_possible > 0.0 {
        (bonus_earned / all_possible) * 100.0
    } else {
        bonus_on_own
    };
    Some(weighted / total_weight + bonus_add)
}

pub fn overall_points_pct(grades: &[Grade]) -> Option<f64> {
    let mut earned_sum = 0.0;
    let mut possible_sum = 0.0;
    for g in grades {
        if let (Some(earned), Some(ref_a)) = (g.points_earned, &g.assignments) {
            let possible = ref_a.points_possible.unwrap_or(0.0);
            if possible > 0.0 {
                earned_sum += earned;
                possible_sum += possible;
            }
        }
    }
    if possible_sum > 0.0 {
        Some((earned_sum / possible_sum) * 100.0)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn weighted_and_marks_calculation() {
        let setup = grade_setup(Some(&json!({
            "mode": "weighted",
            "categories": [
                { "name": "Homework", "weight": 40 },
                { "name": "Test", "weight": 60 }
            ]
        })));
        let entries = vec![
            GradeEntry {
                category: "Homework".into(),
                points_possible: 20.0,
                points_earned: Some(18.0),
                mark_code: None,
            },
            GradeEntry {
                category: "Homework".into(),
                points_possible: 20.0,
                points_earned: None,
                mark_code: Some("EX".into()),
            },
            GradeEntry {
                category: "Test".into(),
                points_possible: 100.0,
                points_earned: Some(85.0),
                mark_code: None,
            },
        ];
        // Homework: 18/20 = 90% * 40 = 3600; Test: 85% * 60 = 5100; total = 8700 / 100 = 87.0
        let pct = class_percent(&entries, &setup).unwrap();
        assert!((pct - 87.0).abs() < 1e-6);
    }
}
