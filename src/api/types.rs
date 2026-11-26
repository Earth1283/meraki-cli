use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct StudentRecord {
    pub id: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub grade_level: Option<i32>,
}

impl StudentRecord {
    pub fn full_name(&self) -> String {
        [self.first_name.as_deref(), self.last_name.as_deref()]
            .into_iter()
            .flatten()
            .filter(|s| !s.trim().is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CategoryWeight {
    pub name: String,
    pub weight: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MarkDef {
    pub code: String,
    pub label: Option<String>,
    pub behavior: String,
    pub value: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ClassInfo {
    pub id: String,
    pub name: String,
    pub subject: Option<String>,
    pub period: Option<i32>,
    pub room: Option<String>,
    pub term: Option<String>,
    pub teacher_id: Option<String>,
    pub teacher_name: Option<String>,
    pub weights: Option<Value>,
    pub grade_level: Option<i32>,
    pub timezone: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ClassNameRef {
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Assignment {
    pub id: String,
    pub title: String,
    pub category: Option<String>,
    pub due_date: Option<String>,
    pub points_possible: Option<f64>,
    pub description: Option<String>,
    pub submission_mode: Option<String>,
    pub rubric_id: Option<String>,
    pub created_at: Option<String>,
    pub status: Option<String>,
    pub class_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GradeAssignmentRef {
    pub title: Option<String>,
    pub points_possible: Option<f64>,
    pub due_date: Option<String>,
    pub class_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Grade {
    pub id: String,
    pub points_earned: Option<f64>,
    pub comment: Option<String>,
    pub updated_at: Option<String>,
    pub assignment_id: String,
    pub assignments: Option<GradeAssignmentRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AttendanceRecord {
    pub id: String,
    pub date: String,
    pub status: String,
    pub note: Option<String>,
    pub class_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CalendarEvent {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub event_date: String,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub location: Option<String>,
    pub category: Option<String>,
    pub color: Option<String>,
    pub audience: Option<String>,
    pub audiences: Option<Vec<String>>,
    pub class_id: Option<String>,
    pub class_ids: Option<Vec<String>>,
    pub grade_level: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Announcement {
    pub id: String,
    pub title: String,
    pub body: String,
    pub created_at: String,
    pub audience: Option<String>,
    pub author_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Message {
    pub id: String,
    pub subject: Option<String>,
    pub body: String,
    pub created_at: String,
    pub read: bool,
    pub read_at: Option<String>,
    pub sender_id: String,
    pub recipient_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MessageContact {
    pub id: String,
    pub full_name: String,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MessageParticipantName {
    pub id: String,
    pub full_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PortfolioItem {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub link: Option<String>,
    pub kind: Option<String>,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Checkin {
    pub id: String,
    pub mood: i32,
    pub note: Option<String>,
    pub date: String,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct BehaviorAssignmentRef {
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct BehaviorStudentRef {
    pub first_name: Option<String>,
    pub last_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct BehaviorNote {
    pub id: String,
    pub kind: Option<String>,
    pub reason: Option<String>,
    pub notes: Option<String>,
    pub date: Option<String>,
    pub scored_zero: Option<bool>,
    pub assignment_id: Option<String>,
    pub assignments: Option<BehaviorAssignmentRef>,
    pub students: Option<BehaviorStudentRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DetentionStudentRef {
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub guardian_email: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Detention {
    pub id: String,
    pub reason: Option<String>,
    pub strike_count: Option<i32>,
    pub scheduled_date: Option<String>,
    pub status: Option<String>,
    pub notes: Option<String>,
    pub created_at: Option<String>,
    pub students: Option<DetentionStudentRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ReportCard {
    pub id: String,
    pub class_id: String,
    pub term: Option<String>,
    pub grade_pct: Option<f64>,
    pub letter: Option<String>,
    pub comment: Option<String>,
    pub published: Option<bool>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Assessment {
    pub id: String,
    pub title: String,
    pub kind: Option<String>,
    pub instructions: Option<String>,
    pub due_at: Option<String>,
    pub available_from: Option<String>,
    pub closes_at: Option<String>,
    pub time_limit_minutes: Option<i32>,
    pub published: Option<bool>,
    pub grammar_check_enabled: Option<bool>,
    pub assignment_id: Option<String>,
    pub class_id: String,
    pub classes: Option<ClassNameRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Discussion {
    pub id: String,
    pub title: String,
    pub prompt: Option<String>,
    pub due_date: Option<String>,
    pub due_at: Option<String>,
    pub required_replies: Option<i32>,
    pub graded: Option<bool>,
    pub points_possible: Option<f64>,
    pub closed: Option<bool>,
    pub assignment_id: Option<String>,
    pub class_id: String,
    pub classes: Option<ClassNameRef>,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct FileUpload {
    pub id: String,
    pub title: Option<String>,
    pub file_name: String,
    pub mime_type: Option<String>,
    pub size_bytes: Option<u64>,
    pub storage_path: String,
    pub audience: Option<String>,
    pub created_at: Option<String>,
    pub uploaded_by: Option<String>,
    pub class_id: Option<String>,
    pub classes: Option<ClassNameRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct EnrollmentStudentRef {
    pub id: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub grade_level: Option<i32>,
    pub student_number: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Enrollment {
    pub id: String,
    pub student_id: String,
    pub class_id: String,
    pub students: Option<EnrollmentStudentRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SubmissionFileRef {
    pub id: Option<String>,
    pub file_name: Option<String>,
    pub storage_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AssignmentSubmission {
    pub id: String,
    pub assignment_id: String,
    pub submitted_at: Option<String>,
    pub status: Option<String>,
    pub body: Option<String>,
    pub teacher_note: Option<String>,
    pub file_upload_id: Option<String>,
    pub file_uploads: Option<SubmissionFileRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SubmissionAnnotation {
    pub id: String,
    pub mark_code: Option<String>,
    pub mark_symbol: Option<String>,
    pub mark_label: Option<String>,
    pub excerpt: Option<String>,
    pub start_offset: Option<usize>,
    pub end_offset: Option<usize>,
    pub comment: Option<String>,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Standard {
    pub id: String,
    pub code: String,
    pub description: Option<String>,
    pub subject: Option<String>,
    pub grade_level: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AssignmentStandardRef {
    pub title: Option<String>,
    pub class_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AssignmentStandard {
    pub id: String,
    pub standard_id: String,
    pub assignment_id: String,
    pub assignments: Option<AssignmentStandardRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AssessmentRef {
    pub title: Option<String>,
    pub class_id: Option<String>,
    pub time_limit_minutes: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AssessmentSubmission {
    pub id: String,
    pub assessment_id: String,
    pub auto_score: Option<f64>,
    pub manual_score: Option<f64>,
    pub total_points: Option<f64>,
    pub status: Option<String>,
    pub submitted_at: Option<String>,
    pub is_late: Option<bool>,
    pub late_accepted: Option<bool>,
    pub assessments: Option<AssessmentRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AssessmentAnswer {
    pub id: String,
    pub question_id: String,
    pub response: Option<Value>,
    pub is_correct: Option<bool>,
    pub points_awarded: Option<f64>,
    pub feedback: Option<String>,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LoginEvent {
    pub id: String,
    pub signed_in_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ActivityItem {
    pub id: Option<String>,
    pub kind: Option<String>,
    #[serde(rename = "classId")]
    pub class_id: Option<String>,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub body: Option<String>,
    pub at: Option<String>,
    #[serde(rename = "studentName")]
    pub student_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Rubric {
    pub id: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub criteria: Option<Value>,
    pub total_points: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RubricScore {
    pub selections: Option<Value>,
    pub comment: Option<String>,
    pub points_earned: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct QuizQuestion {
    pub id: String,
    pub prompt: Option<String>,
    pub question: Option<String>,
    pub title: Option<String>,
    pub kind: Option<String>,
    pub options: Option<Vec<Value>>,
    pub choices: Option<Vec<Value>>,
    pub points: Option<f64>,
}

impl QuizQuestion {
    pub fn display_prompt(&self) -> &str {
        self.prompt
            .as_deref()
            .or(self.question.as_deref())
            .or(self.title.as_deref())
            .unwrap_or("(question)")
    }

    pub fn display_options(&self) -> Vec<String> {
        let list = self.options.as_ref().or(self.choices.as_ref());
        let Some(items) = list else {
            return Vec::new();
        };
        items
            .iter()
            .map(|v| match v {
                Value::String(s) => s.clone(),
                Value::Object(m) => m
                    .get("label")
                    .or_else(|| m.get("text"))
                    .or_else(|| m.get("value"))
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| v.to_string()),
                other => other.to_string(),
            })
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct QuizSubmissionResult {
    #[serde(rename = "submissionId")]
    pub submission_id: Option<String>,
    #[serde(rename = "autoScore")]
    pub auto_score: Option<f64>,
    #[serde(rename = "totalPoints")]
    pub total_points: Option<f64>,
    #[serde(rename = "needsReview")]
    pub needs_review: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AuthenticatorInfo {
    pub id: String,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct EnrollmentStart {
    pub id: String,
    pub qr_svg: String,
    pub secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingMfa {
    pub factor_id: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: Option<i64>,
    pub user_id: String,
    pub email: String,
    pub invisible: bool,
}

#[derive(Debug, Clone)]
pub enum LoginOutcome {
    SignedIn(crate::auth::Session),
    MfaRequired(PendingMfa),
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PageResult<T> {
    pub rows: Vec<T>,
    pub total: Option<u64>,
    pub requested: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct FullDataset {
    pub own_user_id: String,
    pub own_student_id: Option<String>,
    pub own_student_name: String,
    pub classes: Vec<ClassInfo>,
    pub assignments: Vec<Assignment>,
    pub grades: Vec<Grade>,
    pub attendance: Vec<AttendanceRecord>,
    pub calendar: Vec<CalendarEvent>,
    pub announcements: Vec<Announcement>,
    pub messages: Vec<Message>,
    pub message_contacts: Vec<MessageContact>,
    pub message_names: Vec<MessageParticipantName>,
    pub portfolio: Vec<PortfolioItem>,
    pub checkins: Vec<Checkin>,
    pub checkins_unavailable: bool,
    pub behavior_notes: Vec<BehaviorNote>,
    pub detentions: Vec<Detention>,
    pub report_cards: Vec<ReportCard>,
    pub assessments: Vec<Assessment>,
    pub discussions: Vec<Discussion>,
    pub file_uploads: Vec<FileUpload>,
    pub enrollments: Vec<Enrollment>,
    pub assignment_submissions: Vec<AssignmentSubmission>,
    pub assessment_submissions: Vec<AssessmentSubmission>,
    pub standards: Vec<Standard>,
    pub assignment_standards: Vec<AssignmentStandard>,
    pub login_events: Vec<LoginEvent>,
    pub activity: Vec<ActivityItem>,
    pub fetched_at: Option<i64>,
    pub warnings: Vec<String>,
}

impl FullDataset {
    pub fn class_name(&self, class_id: &str) -> &str {
        self.classes
            .iter()
            .find(|c| c.id == class_id)
            .map(|c| c.name.as_str())
            .unwrap_or("Unknown class")
    }

    pub fn participant_name(&self, user_id: &str) -> String {
        if user_id == self.own_user_id {
            return if self.own_student_name.is_empty() {
                "Me".to_string()
            } else {
                self.own_student_name.clone()
            };
        }
        if let Some(p) = self.message_names.iter().find(|n| n.id == user_id) {
            return p.full_name.clone();
        }
        if let Some(c) = self.message_contacts.iter().find(|c| c.id == user_id) {
            return c.full_name.clone();
        }
        if let Some(cl) = self
            .classes
            .iter()
            .find(|c| c.teacher_id.as_deref() == Some(user_id))
        {
            if let Some(name) = &cl.teacher_name {
                return name.clone();
            }
        }
        user_id.chars().take(8).collect()
    }

    pub fn unread_count(&self) -> usize {
        self.messages
            .iter()
            .filter(|m| !m.read && m.recipient_id == self.own_user_id)
            .count()
    }
}
