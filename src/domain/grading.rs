use crate::api::types::FullDataset;
use crate::config::GradingScale;
use crate::domain::analytics::class_grade_stats;
use crate::domain::gradebook::overall_points_pct;

#[derive(Debug, Clone, PartialEq)]
pub struct LetterGrade {
    pub letter: &'static str,
    pub points: f64,
}

const STANDARD: &[(i32, &str, f64)] = &[
    (97, "A+", 4.0),
    (92, "A", 4.0),
    (87, "A-", 3.7),
    (82, "B+", 3.3),
    (77, "B", 3.0),
    (70, "B-", 2.7),
    (65, "C", 2.2),
    (60, "D", 1.7),
    (0, "F", 0.0),
];

pub fn letter_grade(pct: Option<f64>, scale: GradingScale) -> Option<LetterGrade> {
    let p = pct?;
    if !p.is_finite() {
        return None;
    }
    let rounded = p.round().clamp(0.0, 100.0) as i32;
    if scale == GradingScale::Legacy {
        if rounded < 60 {
            return Some(LetterGrade {
                letter: "F",
                points: 0.0,
            });
        }
        let tens = (rounded / 10).min(9);
        let ones = if rounded == 100 { 9 } else { rounded % 10 };
        let (letter, points) = match (tens, ones) {
            (9, 7..=9) => ("A+", 4.0),
            (9, 3..=6) => ("A", 4.0),
            (9, 0..=2) => ("A-", 3.7),
            (8, 7..=9) => ("B+", 3.3),
            (8, 3..=6) => ("B", 3.0),
            (8, 0..=2) => ("B-", 2.7),
            (7, 7..=9) => ("C+", 2.3),
            (7, 3..=6) => ("C", 2.0),
            (7, 0..=2) => ("C-", 1.7),
            (6, 7..=9) => ("D+", 1.3),
            (6, 3..=6) => ("D", 1.0),
            _ => ("D-", 0.7),
        };
        return Some(LetterGrade { letter, points });
    }

    for &(min, letter, points) in STANDARD {
        if rounded >= min {
            return Some(LetterGrade { letter, points });
        }
    }
    None
}

#[derive(Debug, Clone)]
pub struct OverallGrade {
    pub pct: f64,
    pub letter: &'static str,
    pub points: f64,
    pub gpa: Option<f64>,
    pub class_count: usize,
    pub scale: GradingScale,
}

pub fn overall_grade(data: &FullDataset, scale: GradingScale) -> Option<OverallGrade> {
    let pct = overall_points_pct(&data.grades)?;
    let lg = letter_grade(Some(pct), scale)?;
    let class_pcts: Vec<f64> = data
        .classes
        .iter()
        .filter_map(|c| class_grade_stats(data, &c.id).current_pct)
        .collect();
    let gpa = if class_pcts.is_empty() {
        None
    } else {
        let sum: f64 = class_pcts
            .iter()
            .filter_map(|p| letter_grade(Some(*p), scale).map(|l| l.points))
            .sum();
        Some(sum / class_pcts.len() as f64)
    };
    Some(OverallGrade {
        pct,
        letter: lg.letter,
        points: lg.points,
        gpa,
        class_count: class_pcts.len(),
        scale,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_and_legacy_scales() {
        assert_eq!(
            letter_grade(Some(91.6), GradingScale::Standard).unwrap().letter,
            "A"
        );
        assert_eq!(
            letter_grade(Some(72.0), GradingScale::Standard).unwrap().letter,
            "B-"
        );
        assert_eq!(
            letter_grade(Some(78.0), GradingScale::Legacy).unwrap().letter,
            "C+"
        );
    }
}
