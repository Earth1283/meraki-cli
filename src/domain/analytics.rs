use std::collections::HashMap;

use crate::api::types::FullDataset;
use crate::domain::gradebook::{
    class_percent, counted_points, grade_setup, is_extra_credit, GradeEntry,
};
use crate::domain::marks::mark_code;

pub const DEFAULT_TARGET_PCT: f64 = 90.0;

#[derive(Debug, Clone)]
pub struct CategoryBreakdown {
    pub category: String,
    pub earned: f64,
    pub possible: f64,
    pub pct: f64,
}

#[derive(Debug, Clone)]
pub struct ClassGradeStats {
    pub current_pct: Option<f64>,
    pub low_pct: Option<f64>,
    pub high_pct: Option<f64>,
    pub earned_points: f64,
    pub graded_possible: f64,
    pub remaining_possible: f64,
    pub total_assignments: usize,
    pub category_breakdown: Vec<CategoryBreakdown>,
    pub trend: Vec<(String, f64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectionStatus {
    Final,
    Guaranteed,
    Unreachable,
    OnTrack,
}

#[derive(Debug, Clone)]
pub struct TargetProjection {
    pub status: ProjectionStatus,
    pub diff_from_current: Option<f64>,
    pub required_avg_pct: Option<f64>,
    pub max_achievable_pct: Option<f64>,
}

pub fn class_grade_stats_with_whatif(
    data: &FullDataset,
    class_id: &str,
    whatif_scores: Option<&HashMap<String, f64>>,
    extra_whatif: Option<(f64, f64)>,
) -> ClassGradeStats {
    let class = data.classes.iter().find(|c| c.id == class_id);
    let setup = grade_setup(class.and_then(|c| c.weights.as_ref()));
    let assignments: Vec<_> = data
        .assignments
        .iter()
        .filter(|a| a.class_id == class_id && a.points_possible.is_some())
        .collect();

    let mut graded: Vec<(GradeEntry, String)> = Vec::new();
    let mut remaining: Vec<GradeEntry> = Vec::new();
    let mut earned_points = 0.0;
    let mut graded_possible = 0.0;
    let mut remaining_possible = 0.0;
    let mut category_totals: HashMap<String, (f64, f64)> = HashMap::new();

    for a in &assignments {
        let possible = a.points_possible.unwrap_or(0.0);
        let category = a.category.clone().unwrap_or_else(|| "Other".to_string());
        let g = data.grades.iter().find(|g| {
            g.assignment_id == a.id
                && (g.points_earned.is_some() || mark_code(g.comment.as_deref()).is_some())
        });

        let whatif_override = whatif_scores.and_then(|m| m.get(&a.id).copied());

        if g.is_none() && whatif_override.is_none() {
            if !is_extra_credit(Some(&category)) {
                remaining_possible += possible;
                remaining.push(GradeEntry {
                    category,
                    points_possible: possible,
                    points_earned: None,
                    mark_code: None,
                });
            }
            continue;
        }

        let entry = GradeEntry {
            category: category.clone(),
            points_possible: possible,
            points_earned: g.and_then(|gr| gr.points_earned).or(whatif_override),
            mark_code: g.and_then(|gr| mark_code(gr.comment.as_deref())),
        };
        let Some(earned) = counted_points(&entry, &setup.marks) else {
            continue;
        };

        let date = g
            .and_then(|gr| gr.updated_at.clone())
            .unwrap_or_default();
        graded.push((entry, date));
        earned_points += earned;
        if !is_extra_credit(Some(&category)) {
            graded_possible += possible;
        }
        let slot = category_totals.entry(category).or_insert((0.0, 0.0));
        slot.0 += earned;
        slot.1 += possible;
    }

    if let Some((extra_e, extra_p)) = extra_whatif {
        if extra_p > 0.0 {
            let entry = GradeEntry {
                category: "What-if".to_string(),
                points_possible: extra_p,
                points_earned: Some(extra_e),
                mark_code: None,
            };
            graded.push((entry, String::new()));
            earned_points += extra_e;
            graded_possible += extra_p;
        }
    }

    graded.sort_by(|a, b| a.1.cmp(&b.1));
    let entries: Vec<GradeEntry> = graded.iter().map(|(e, _)| e.clone()).collect();
    let mut trend = Vec::new();
    for (i, (_, dt)) in graded.iter().enumerate() {
        if let Some(pct) = class_percent(&entries[..=i], &setup) {
            trend.push((dt.clone(), pct));
        }
    }

    let mut category_breakdown: Vec<CategoryBreakdown> = category_totals
        .into_iter()
        .filter(|(_, (_, p))| *p > 0.0)
        .map(|(category, (earned, possible))| CategoryBreakdown {
            category,
            earned,
            possible,
            pct: (earned / possible) * 100.0,
        })
        .collect();
    category_breakdown.sort_by(|a, b| a.category.cmp(&b.category));

    let current_pct = class_percent(&entries, &setup);
    let with_remaining = |share: f64| -> Option<f64> {
        let mut combined = entries.clone();
        for r in &remaining {
            let mut copy = r.clone();
            copy.points_earned = Some(copy.points_possible * share);
            combined.push(copy);
        }
        class_percent(&combined, &setup)
    };

    ClassGradeStats {
        current_pct,
        low_pct: if remaining.is_empty() {
            current_pct
        } else {
            with_remaining(0.0)
        },
        high_pct: if remaining.is_empty() {
            current_pct
        } else {
            with_remaining(1.0)
        },
        earned_points,
        graded_possible,
        remaining_possible,
        total_assignments: assignments.len(),
        category_breakdown,
        trend,
    }
}

pub fn class_grade_stats(data: &FullDataset, class_id: &str) -> ClassGradeStats {
    class_grade_stats_with_whatif(data, class_id, None, None)
}

pub fn target_projection(stats: &ClassGradeStats, target_pct: f64) -> TargetProjection {
    let diff_from_current = stats.current_pct.map(|c| target_pct - c);
    match (stats.low_pct, stats.high_pct) {
        (Some(low), Some(high)) if stats.remaining_possible > 0.0 && high > low => {
            let req = ((target_pct - low) / (high - low)) * 100.0;
            let status = if req <= 0.0 {
                ProjectionStatus::Guaranteed
            } else if req > 100.0 {
                ProjectionStatus::Unreachable
            } else {
                ProjectionStatus::OnTrack
            };
            TargetProjection {
                status,
                diff_from_current,
                required_avg_pct: Some(req),
                max_achievable_pct: Some(high),
            }
        }
        _ => TargetProjection {
            status: ProjectionStatus::Final,
            diff_from_current,
            required_avg_pct: None,
            max_achievable_pct: stats.high_pct.or(stats.current_pct),
        },
    }
}
