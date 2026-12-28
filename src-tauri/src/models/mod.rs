use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionSettings {
    pub id: i64,
    pub name: String,
    pub base_url: String,
    pub comment_max_length: i32,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub theme: String,
    pub week_starts_on: String,
    pub ai_enabled: bool,
    pub ai_base_url: String,
    pub ai_model: String,
    pub inbox_path: Option<String>,
    pub outlook_client_id: Option<String>,
    pub calendar_ignore_keywords: Vec<String>,
    pub calendar_consolidate_keywords: Vec<String>,
    #[serde(default)]
    pub default_project_id: Option<i64>,
    #[serde(default)]
    pub default_project_name: Option<String>,
    #[serde(default)]
    pub default_activity_id: Option<i64>,
    #[serde(default)]
    pub default_activity_name: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            week_starts_on: "sunday".into(),
            ai_enabled: false,
            ai_base_url: "https://api.openai.com/v1".into(),
            ai_model: "gpt-4o-mini".into(),
            inbox_path: None,
            outlook_client_id: None,
            calendar_ignore_keywords: vec![
                "personal".into(),
                "ooo".into(),
                "out of office".into(),
                "focus time".into(),
            ],
            calendar_consolidate_keywords: vec![
                "scrum".into(),
                "standup".into(),
                "discussion".into(),
                "sync".into(),
                "1:1".into(),
                "one on one".into(),
            ],
            default_project_id: None,
            default_project_name: None,
            default_activity_id: None,
            default_activity_name: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedmineProject {
    pub id: i64,
    pub name: String,
    pub identifier: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedmineIssue {
    pub id: i64,
    pub project_id: i64,
    pub project_name: String,
    pub subject: String,
    pub tracker_name: Option<String>,
    pub status_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedmineActivity {
    pub id: i64,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedmineTimeEntry {
    pub id: i64,
    pub project_id: i64,
    pub project_name: String,
    pub issue_id: Option<i64>,
    pub activity_id: Option<i64>,
    pub activity_name: Option<String>,
    pub hours: f64,
    pub comments: Option<String>,
    pub spent_on: String,
    pub updated_on: Option<String>,
    pub user_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionTestResult {
    pub ok: bool,
    pub user_name: Option<String>,
    pub user_login: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TimesheetStatus {
    Draft,
    Reviewing,
    Submitting,
    Submitted,
    Partial,
}

impl TimesheetStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Reviewing => "reviewing",
            Self::Submitting => "submitting",
            Self::Submitted => "submitted",
            Self::Partial => "partial",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "reviewing" => Self::Reviewing,
            "submitting" => Self::Submitting,
            "submitted" => Self::Submitted,
            "partial" => Self::Partial,
            _ => Self::Draft,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EntryStatus {
    Suggested,
    Draft,
    Approved,
    Submitting,
    Submitted,
    Modified,
    Failed,
    Unknown,
}

impl EntryStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Suggested => "suggested",
            Self::Draft => "draft",
            Self::Approved => "approved",
            Self::Submitting => "submitting",
            Self::Submitted => "submitted",
            Self::Modified => "modified",
            Self::Failed => "failed",
            Self::Unknown => "unknown",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "suggested" => Self::Suggested,
            "approved" => Self::Approved,
            "submitting" => Self::Submitting,
            "submitted" => Self::Submitted,
            "modified" => Self::Modified,
            "failed" => Self::Failed,
            "unknown" => Self::Unknown,
            _ => Self::Draft,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DayType {
    Working,
    Leave,
    Holiday,
}

impl DayType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Working => "working",
            Self::Leave => "leave",
            Self::Holiday => "holiday",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "leave" => Self::Leave,
            "holiday" => Self::Holiday,
            _ => Self::Working,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SourceType {
    Manual,
    Worklog,
    Recurring,
    Inbox,
    Calendar,
    Redmine,
}

impl SourceType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Worklog => "worklog",
            Self::Recurring => "recurring",
            Self::Inbox => "inbox",
            Self::Calendar => "calendar",
            Self::Redmine => "redmine",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "worklog" => Self::Worklog,
            "recurring" => Self::Recurring,
            "inbox" => Self::Inbox,
            "calendar" => Self::Calendar,
            "redmine" => Self::Redmine,
            _ => Self::Manual,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeeklyTimesheet {
    pub id: i64,
    pub week_start: String,
    pub week_end: String,
    pub status: String,
    pub connection_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimesheetDay {
    pub id: i64,
    pub timesheet_id: i64,
    pub day_date: String,
    pub day_type: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimesheetEntry {
    pub id: i64,
    pub timesheet_id: i64,
    pub entry_date: String,
    pub project_id: Option<i64>,
    pub project_name: Option<String>,
    pub redmine_issue_id: Option<i64>,
    pub issue_subject: Option<String>,
    pub jira_reference: Option<String>,
    pub activity_id: Option<i64>,
    pub activity_name: Option<String>,
    pub hours: Option<f64>,
    pub description: Option<String>,
    pub source_type: String,
    pub status: String,
    pub redmine_time_entry_id: Option<i64>,
    pub redmine_updated_on: Option<String>,
    pub error_message: Option<String>,
    pub fingerprint: Option<String>,
    pub proposed_issue_subject: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryUpdate {
    pub entry_date: Option<String>,
    pub project_id: Option<i64>,
    pub project_name: Option<String>,
    pub redmine_issue_id: Option<i64>,
    pub issue_subject: Option<String>,
    pub jira_reference: Option<String>,
    pub activity_id: Option<i64>,
    pub activity_name: Option<String>,
    pub hours: Option<f64>,
    #[serde(default)]
    pub clear_hours: bool,
    /// Unset the Redmine issue. Ignored when `redmine_issue_id` is given.
    #[serde(default)]
    pub clear_issue: bool,
    pub description: Option<String>,
    pub proposed_issue_subject: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualEntryInput {
    pub timesheet_id: i64,
    pub entry_date: String,
    pub project_id: Option<i64>,
    pub project_name: Option<String>,
    pub redmine_issue_id: Option<i64>,
    pub issue_subject: Option<String>,
    pub jira_reference: Option<String>,
    pub activity_id: Option<i64>,
    pub activity_name: Option<String>,
    pub hours: Option<f64>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityTemplate {
    pub id: i64,
    pub name: String,
    pub default_hours: Option<f64>,
    pub default_description: Option<String>,
    pub generation_mode: String,
    pub applicable_days: Vec<String>,
    pub project_id: Option<i64>,
    pub project_name: Option<String>,
    pub redmine_issue_id: Option<i64>,
    pub issue_subject: Option<String>,
    pub activity_id: Option<i64>,
    pub activity_name: Option<String>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeekOverride {
    pub id: i64,
    pub timesheet_id: i64,
    pub template_id: i64,
    pub scope: String,
    pub day_date: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueMapping {
    pub id: i64,
    pub connection_id: i64,
    pub jira_reference: String,
    pub redmine_issue_id: i64,
    pub redmine_project_id: Option<i64>,
    pub issue_subject: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceRecord {
    pub id: i64,
    pub timesheet_id: i64,
    pub source_type: String,
    pub external_reference: Option<String>,
    pub fingerprint: Option<String>,
    pub raw_data: Option<String>,
    pub processing_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FavouriteIssue {
    pub id: i64,
    pub connection_id: i64,
    pub project_id: i64,
    pub project_name: String,
    pub redmine_issue_id: i64,
    pub issue_subject: String,
    pub jira_reference: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentIssue {
    pub project_id: i64,
    pub project_name: String,
    pub redmine_issue_id: i64,
    pub issue_subject: String,
    pub jira_reference: Option<String>,
    pub last_used_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchResult {
    pub jira_reference: String,
    pub status: String,
    pub issue: Option<RedmineIssue>,
    pub candidates: Vec<RedmineIssue>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedWorklogLine {
    pub line_number: usize,
    pub raw: String,
    pub day: Option<String>,
    pub entry_date: Option<String>,
    pub jira_reference: Option<String>,
    pub description: Option<String>,
    pub hours: Option<f64>,
    pub parse_ok: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorklogImportResult {
    pub week_start: Option<String>,
    pub lines: Vec<ParsedWorklogLine>,
    pub created_entry_ids: Vec<i64>,
    pub updated_entry_ids: Vec<i64>,
    pub matched_issues: usize,
    pub skipped_duplicates: usize,
    pub unresolved_count: usize,
    pub outside_week: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorklogWeekCount {
    pub week_start: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorklogPreview {
    pub this_week: Vec<ParsedWorklogLine>,
    pub problems: Vec<ParsedWorklogLine>,
    pub other_weeks: Vec<WorklogWeekCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxItem {
    pub source: String,
    pub external_id: String,
    pub date: String,
    pub reference: Option<String>,
    pub description: Option<String>,
    pub hours: Option<f64>,
    pub project_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEvent {
    pub id: String,
    pub title: String,
    pub start: String,
    pub end: String,
    pub description: Option<String>,
    pub is_cancelled: bool,
    pub duration_hours: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarImportResult {
    pub events: Vec<CalendarEvent>,
    pub suggestions: Vec<TimesheetEntry>,
    pub overlaps: Vec<String>,
    pub ignored: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmissionPreviewItem {
    pub entry_id: i64,
    pub action: String,
    pub payload: serde_json::Value,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmissionPreview {
    pub items: Vec<SubmissionPreviewItem>,
    pub issue_proposals: Vec<IssueProposal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueProposal {
    pub entry_id: i64,
    pub project_id: i64,
    pub subject: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmissionResult {
    pub submitted: usize,
    pub failed: usize,
    pub unknown: usize,
    pub created_issues: usize,
    pub results: Vec<EntrySubmissionResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntrySubmissionResult {
    pub entry_id: i64,
    pub status: String,
    pub redmine_time_entry_id: Option<i64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeeklyReport {
    pub week_start: String,
    pub week_end: String,
    pub total_hours: f64,
    pub submitted_hours: f64,
    pub draft_hours: f64,
    pub by_day: Vec<DaySummary>,
    pub by_project: Vec<ProjectSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DaySummary {
    pub date: String,
    pub hours: f64,
    pub day_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub project_id: Option<i64>,
    pub project_name: String,
    pub hours: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeekSnapshot {
    pub timesheet: WeeklyTimesheet,
    pub days: Vec<TimesheetDay>,
    pub entries: Vec<TimesheetEntry>,
    pub unresolved: Vec<TimesheetEntry>,
    pub totals_by_day: Vec<DaySummary>,
    pub total_hours: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSuggestionRequest {
    pub kind: String,
    pub text: String,
    pub context: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSuggestionResult {
    pub suggestion: String,
    pub preview_prompt: String,
}

#[derive(Debug, Clone)]
pub struct WeekBounds {
    pub start: NaiveDate,
    pub end: NaiveDate,
}
