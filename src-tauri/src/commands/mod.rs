use crate::ai;
use crate::config::{self, secrets};
use crate::matching;
use crate::models::*;
use crate::redmine::RedmineClient;
use crate::sources::{calendar, inbox, recurring, worklog};
use crate::state::AppState;
use crate::submission;
use crate::timesheet;
use tauri::State;

fn map_err(e: impl ToString) -> String {
    e.to_string()
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    Ok(state.settings())
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: AppSettings) -> Result<(), String> {
    state.save_settings(settings)
}

#[tauri::command]
pub fn get_connection(state: State<'_, AppState>) -> Result<Option<ConnectionSettings>, String> {
    state.db.get_default_connection()
}

#[tauri::command]
pub fn save_connection(
    state: State<'_, AppState>,
    name: String,
    base_url: String,
    api_key: String,
    comment_max_length: Option<i32>,
) -> Result<ConnectionSettings, String> {
    let id = state.db.ensure_default_connection(&name, &base_url)?;
    let max = comment_max_length.unwrap_or(255);
    state.db.update_connection(id, &name, &base_url, max)?;
    if !api_key.trim().is_empty() {
        secrets::save_redmine_api_key(id, &api_key)?;
    }
    state
        .db
        .get_default_connection()?
        .ok_or_else(|| "Connection missing after save".into())
}

#[tauri::command]
pub fn has_redmine_api_key(state: State<'_, AppState>) -> Result<bool, String> {
    Ok(state
        .db
        .get_default_connection()?
        .map(|c| secrets::has_redmine_api_key(c.id))
        .unwrap_or(false))
}

#[tauri::command]
pub async fn test_redmine_connection(
    state: State<'_, AppState>,
    base_url: Option<String>,
    api_key: Option<String>,
) -> Result<ConnectionTestResult, String> {
    let (url, key) = if let (Some(u), Some(k)) = (base_url, api_key) {
        if !u.trim().is_empty() && !k.trim().is_empty() {
            (u, k)
        } else {
            let conn = state
                .db
                .get_default_connection()?
                .ok_or_else(|| "No connection configured".to_string())?;
            let key = secrets::get_redmine_api_key(conn.id)
                .ok_or_else(|| "API key missing".to_string())?;
            (conn.base_url, key)
        }
    } else {
        let conn = state
            .db
            .get_default_connection()?
            .ok_or_else(|| "No connection configured".to_string())?;
        let key =
            secrets::get_redmine_api_key(conn.id).ok_or_else(|| "API key missing".to_string())?;
        (conn.base_url, key)
    };
    let client = RedmineClient::new(&url, &key)?;
    Ok(client.test_connection().await)
}

#[tauri::command]
pub async fn list_projects(state: State<'_, AppState>) -> Result<Vec<RedmineProject>, String> {
    let (_, client) = state.require_client()?;
    client.list_projects().await
}

#[tauri::command]
pub async fn search_issues(
    state: State<'_, AppState>,
    project_id: Option<i64>,
    query: String,
) -> Result<Vec<RedmineIssue>, String> {
    let (_, client) = state.require_client()?;
    client.search_issues(project_id, &query).await
}

#[tauri::command]
pub async fn list_activities(state: State<'_, AppState>) -> Result<Vec<RedmineActivity>, String> {
    let (_, client) = state.require_client()?;
    client.list_activities().await
}

#[tauri::command]
pub fn open_week(state: State<'_, AppState>, date: String) -> Result<WeekSnapshot, String> {
    let conn_id = state.db.get_default_connection()?.map(|c| c.id);
    timesheet::open_or_create_week(&state.db, &date, conn_id)
}

#[tauri::command]
pub fn get_week(state: State<'_, AppState>, timesheet_id: i64) -> Result<WeekSnapshot, String> {
    timesheet::snapshot(&state.db, timesheet_id)
}

#[tauri::command]
pub fn list_weeks(state: State<'_, AppState>) -> Result<Vec<WeeklyTimesheet>, String> {
    state.db.list_timesheets()
}

#[tauri::command]
pub async fn refresh_week(
    state: State<'_, AppState>,
    timesheet_id: i64,
) -> Result<WeekSnapshot, String> {
    let (_, client) = state.require_client()?;
    timesheet::refresh_redmine_entries(&state.db, &client, timesheet_id).await
}

#[tauri::command]
pub fn set_day_type(
    state: State<'_, AppState>,
    timesheet_id: i64,
    day_date: String,
    day_type: String,
    note: Option<String>,
) -> Result<WeekSnapshot, String> {
    state
        .db
        .set_day_type(timesheet_id, &day_date, &day_type, note.as_deref())?;
    if day_type == "leave" || day_type == "holiday" {
        let removed = state.db.clear_day_unsent(timesheet_id, &day_date)?;
        if removed > 0 {
            state.db.audit(
                "clear_day_unsent",
                "timesheet",
                Some(timesheet_id),
                &format!("Cleared {removed} unsent entries on {day_date} ({day_type})"),
            );
        }
    }
    timesheet::snapshot(&state.db, timesheet_id)
}

#[tauri::command]
pub fn add_manual_entry(
    state: State<'_, AppState>,
    input: ManualEntryInput,
) -> Result<TimesheetEntry, String> {
    let id = state.db.insert_entry(&TimesheetEntry {
        id: 0,
        timesheet_id: input.timesheet_id,
        entry_date: input.entry_date,
        project_id: input.project_id,
        project_name: input.project_name.clone(),
        redmine_issue_id: input.redmine_issue_id,
        issue_subject: input.issue_subject.clone(),
        jira_reference: input.jira_reference.clone(),
        activity_id: input.activity_id,
        activity_name: input.activity_name,
        hours: input.hours,
        description: input.description,
        source_type: "manual".into(),
        status: "draft".into(),
        redmine_time_entry_id: None,
        redmine_updated_on: None,
        error_message: None,
        fingerprint: None,
        proposed_issue_subject: None,
    })?;
    if let (Some(pid), Some(iid), Some(pname), Some(subject)) = (
        input.project_id,
        input.redmine_issue_id,
        input.project_name,
        input.issue_subject,
    ) {
        if let Some(conn) = state.db.get_default_connection()? {
            let _ = state.db.touch_recent_issue(
                &RecentIssue {
                    project_id: pid,
                    project_name: pname,
                    redmine_issue_id: iid,
                    issue_subject: subject,
                    jira_reference: input.jira_reference,
                    last_used_at: String::new(),
                },
                conn.id,
            );
        }
    }
    state.db.get_entry(id)
}

#[tauri::command]
pub fn update_entry(
    state: State<'_, AppState>,
    entry_id: i64,
    update: EntryUpdate,
) -> Result<TimesheetEntry, String> {
    state.db.update_entry(entry_id, &update)
}

#[tauri::command]
pub fn delete_entry(state: State<'_, AppState>, entry_id: i64) -> Result<(), String> {
    let entry = state.db.get_entry(entry_id)?;
    if entry.source_type == "recurring" {
        // Best-effort: fingerprint encodes template id as recurring|{id}|date|week
        if let Some(fp) = &entry.fingerprint {
            // stored as hex of sha, so we also record by parsing isn't possible;
            // callers should pass template via separate command when deleting recurring.
            let _ = fp;
        }
    }
    state.db.delete_entry(entry_id)
}

/// Delete unsent drafts for one day, or for the whole week when no day is given.
#[tauri::command]
pub fn clear_drafts(
    state: State<'_, AppState>,
    timesheet_id: i64,
    day_date: Option<String>,
) -> Result<WeekSnapshot, String> {
    let removed = state.db.clear_drafts(timesheet_id, day_date.as_deref())?;
    state.db.audit(
        "clear_drafts",
        "timesheet",
        Some(timesheet_id),
        &format!(
            "Removed {removed} drafts from {}",
            day_date.as_deref().unwrap_or("the week")
        ),
    );
    timesheet::snapshot(&state.db, timesheet_id)
}

#[tauri::command]
pub fn delete_recurring_occurrence(
    state: State<'_, AppState>,
    entry_id: i64,
    template_id: i64,
) -> Result<(), String> {
    let entry = state.db.get_entry(entry_id)?;
    state
        .db
        .record_recurring_deleted(entry.timesheet_id, template_id, &entry.entry_date)?;
    state.db.delete_entry(entry_id)
}

#[tauri::command]
pub fn accept_suggestion(
    state: State<'_, AppState>,
    entry_id: i64,
) -> Result<TimesheetEntry, String> {
    timesheet::accept_suggestion(&state.db, entry_id)
}

#[tauri::command]
pub fn approve_entries(state: State<'_, AppState>, entry_ids: Vec<i64>) -> Result<(), String> {
    timesheet::approve_entries(&state.db, &entry_ids)
}

#[tauri::command]
pub fn list_templates(state: State<'_, AppState>) -> Result<Vec<ActivityTemplate>, String> {
    state.db.list_templates()
}

#[tauri::command]
pub fn save_template(
    state: State<'_, AppState>,
    template: ActivityTemplate,
) -> Result<ActivityTemplate, String> {
    let id = state.db.save_template(&template)?;
    state
        .db
        .list_templates()?
        .into_iter()
        .find(|t| t.id == id)
        .ok_or_else(|| "Template not found after save".into())
}

#[tauri::command]
pub fn delete_template(state: State<'_, AppState>, template_id: i64) -> Result<(), String> {
    state.db.delete_template(template_id)
}

#[tauri::command]
pub fn generate_recurring(
    state: State<'_, AppState>,
    timesheet_id: i64,
) -> Result<WeekSnapshot, String> {
    recurring::generate_for_week(&state.db, timesheet_id, None)?;
    timesheet::snapshot(&state.db, timesheet_id)
}

#[tauri::command]
pub fn save_week_override(
    state: State<'_, AppState>,
    override_row: WeekOverride,
) -> Result<(), String> {
    state.db.save_week_override(&override_row)?;
    Ok(())
}

fn parse_worklog(
    timesheet: &WeeklyTimesheet,
    file_name: &str,
    bytes: &[u8],
) -> Result<WorklogImportResult, String> {
    let default = chrono::NaiveDate::parse_from_str(&timesheet.week_start, "%Y-%m-%d").ok();
    worklog::parse_file(file_name, bytes, default)
}

#[tauri::command]
pub fn preview_worklog(
    state: State<'_, AppState>,
    timesheet_id: i64,
    file_name: String,
    bytes: Vec<u8>,
) -> Result<WorklogPreview, String> {
    let timesheet = state.db.get_timesheet(timesheet_id)?;
    let parsed = parse_worklog(&timesheet, &file_name, &bytes)?;
    Ok(worklog::build_preview(&timesheet, parsed))
}

#[tauri::command]
pub async fn import_worklog(
    state: State<'_, AppState>,
    timesheet_id: i64,
    file_name: String,
    bytes: Vec<u8>,
) -> Result<WorklogImportResult, String> {
    let timesheet = state.db.get_timesheet(timesheet_id)?;
    let parsed = parse_worklog(&timesheet, &file_name, &bytes)?;
    let settings = state.settings();
    let mut result =
        worklog::import_parsed_with_defaults(&state.db, timesheet_id, &parsed, Some(&settings))?;
    // Link newly created JIRA references to existing Redmine issues when possible.
    if let Ok((conn_id, client)) = state.require_client() {
        for id in result.created_entry_ids.clone() {
            let entry = state.db.get_entry(id)?;
            let Some(reference) = entry.jira_reference.clone() else {
                continue;
            };
            match matching::match_reference(&state.db, &client, conn_id, &reference).await {
                Ok(matched) => {
                    if matching::apply_match_to_entry(&state.db, &entry, &reference, &matched)? {
                        result.matched_issues += 1;
                    } else if matched.status == "missing" || matched.status == "ambiguous" {
                        result.unresolved_count += 1;
                    }
                }
                Err(e) => {
                    tracing::warn!("Could not match {reference}: {e}");
                    result.unresolved_count += 1;
                }
            }
        }
    }
    Ok(result)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Open a native file picker for work log files. Returns None if cancelled.
#[tauri::command]
pub async fn pick_worklog_file(
    app: tauri::AppHandle,
    extensions: Vec<String>,
) -> Result<Option<PickedFile>, String> {
    use tauri_plugin_dialog::DialogExt;
    const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;
    let exts: Vec<String> = extensions
        .iter()
        .map(|e| e.trim_start_matches('.').to_string())
        .filter(|e| !e.is_empty())
        .collect();
    let ext_refs: Vec<&str> = exts.iter().map(String::as_str).collect();
    let mut dialog = app.dialog().file().set_title("Choose a work log file");
    if !ext_refs.is_empty() {
        dialog = dialog.add_filter("Work log", &ext_refs);
    }
    let Some(picked) = dialog.blocking_pick_file() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string());
    let meta = std::fs::metadata(&path).map_err(|e| format!("Could not read {name}: {e}"))?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(format!("{name} is larger than 5 MB."));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("Could not read {name}: {e}"))?;
    Ok(Some(PickedFile { name, bytes }))
}

/// Ask where to save a blank month work log. Returns the path, or None if cancelled.
#[tauri::command]
pub async fn export_worklog_template(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    timesheet_id: i64,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let timesheet = state.db.get_timesheet(timesheet_id)?;
    // The middle of the week decides the month when a week spans two.
    let date = chrono::NaiveDate::parse_from_str(&timesheet.week_start, "%Y-%m-%d")
        .map_err(|e| e.to_string())?
        + chrono::Duration::days(3);
    let Some(target) = app
        .dialog()
        .file()
        .set_title("Save work log template")
        .set_file_name(format!("worklog-{}.txt", date.format("%Y-%m")))
        .add_filter("Text file", &["txt"])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = target.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, worklog::month_template(date))
        .map_err(|e| format!("Could not save the template: {e}"))?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
pub async fn match_entry_issue(
    state: State<'_, AppState>,
    entry_id: i64,
) -> Result<MatchResult, String> {
    let (conn_id, client) = state.require_client()?;
    let entry = state.db.get_entry(entry_id)?;
    let reference = entry
        .jira_reference
        .clone()
        .or_else(|| {
            entry
                .description
                .as_ref()
                .and_then(|d| matching::extract_jira_reference(d))
        })
        .ok_or_else(|| "No JIRA reference on entry".to_string())?;
    let result = matching::match_reference(&state.db, &client, conn_id, &reference).await?;
    matching::apply_match_to_entry(&state.db, &entry, &reference, &result)?;
    Ok(result)
}

#[tauri::command]
pub async fn match_all_issues(
    state: State<'_, AppState>,
    timesheet_id: i64,
) -> Result<Vec<MatchResult>, String> {
    let entries = state.db.list_entries(timesheet_id)?;
    let mut results = Vec::new();
    for entry in entries {
        if entry.jira_reference.is_none() && entry.redmine_issue_id.is_some() {
            continue;
        }
        // Updating a suggestion would turn it into a draft; match it once accepted.
        if entry.jira_reference.is_none() || entry.status == "suggested" {
            continue;
        }
        // Re-use command logic inline
        let (conn_id, client) = state.require_client()?;
        let reference = entry.jira_reference.clone().unwrap();
        let result = matching::match_reference(&state.db, &client, conn_id, &reference).await?;
        matching::apply_match_to_entry(&state.db, &entry, &reference, &result)?;
        results.push(result);
    }
    Ok(results)
}

#[tauri::command]
pub fn list_favourites(state: State<'_, AppState>) -> Result<Vec<FavouriteIssue>, String> {
    let conn = state
        .db
        .get_default_connection()?
        .ok_or_else(|| "No connection".to_string())?;
    state.db.list_favourites(conn.id)
}

#[tauri::command]
pub fn add_favourite(state: State<'_, AppState>, fav: FavouriteIssue) -> Result<(), String> {
    let conn = state
        .db
        .get_default_connection()?
        .ok_or_else(|| "No connection".to_string())?;
    let mut f = fav;
    f.connection_id = conn.id;
    state.db.add_favourite(&f)?;
    Ok(())
}

#[tauri::command]
pub fn remove_favourite(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state.db.remove_favourite(id)
}

#[tauri::command]
pub fn list_recent_issues(state: State<'_, AppState>) -> Result<Vec<RecentIssue>, String> {
    let conn = state
        .db
        .get_default_connection()?
        .ok_or_else(|| "No connection".to_string())?;
    state.db.list_recent_issues(conn.id)
}

#[tauri::command]
pub fn preview_submission(
    state: State<'_, AppState>,
    timesheet_id: i64,
) -> Result<SubmissionPreview, String> {
    let max = state
        .db
        .get_default_connection()?
        .map(|c| c.comment_max_length)
        .unwrap_or(255);
    submission::build_preview(&state.db, timesheet_id, max)
}

#[tauri::command]
pub async fn submit_timesheet(
    state: State<'_, AppState>,
    timesheet_id: i64,
    dry_run: bool,
) -> Result<SubmissionResult, String> {
    let (_, client) = state.require_client()?;
    submission::submit_approved(&state.db, &client, timesheet_id, dry_run).await
}

#[tauri::command]
pub async fn resolve_unknown_entry(
    state: State<'_, AppState>,
    entry_id: i64,
) -> Result<TimesheetEntry, String> {
    let (_, client) = state.require_client()?;
    submission::resolve_unknown(&state.db, &client, entry_id).await
}

#[tauri::command]
pub fn get_weekly_report(
    state: State<'_, AppState>,
    timesheet_id: i64,
) -> Result<WeeklyReport, String> {
    timesheet::build_report(&state.db, timesheet_id)
}

#[tauri::command]
pub fn import_inbox(state: State<'_, AppState>, timesheet_id: i64) -> Result<WeekSnapshot, String> {
    let settings = state.settings();
    let dir = config::ensure_inbox(&state.app_data_dir, settings.inbox_path.as_deref())?;
    inbox::import_inbox(&state.db, timesheet_id, &dir)?;
    timesheet::snapshot(&state.db, timesheet_id)
}

#[tauri::command]
pub fn get_inbox_path(state: State<'_, AppState>) -> Result<String, String> {
    let settings = state.settings();
    let dir = config::ensure_inbox(&state.app_data_dir, settings.inbox_path.as_deref())?;
    Ok(dir.display().to_string())
}

#[tauri::command]
pub fn import_ics(
    state: State<'_, AppState>,
    timesheet_id: i64,
    content: String,
) -> Result<CalendarImportResult, String> {
    let timesheet = state.db.get_timesheet(timesheet_id)?;
    let settings = state.settings();
    let events = calendar::parse_ics(&content)?;
    let mut result = calendar::consolidate_events(
        &events,
        &timesheet.week_start,
        &timesheet.week_end,
        &settings.calendar_ignore_keywords,
        &settings.calendar_consolidate_keywords,
    );
    let ids = calendar::import_calendar(&state.db, timesheet_id, &result)?;
    // Reload suggestions with real ids
    let entries = state.db.list_entries(timesheet_id)?;
    result.suggestions = entries
        .into_iter()
        .filter(|e| ids.contains(&e.id))
        .collect();
    Ok(result)
}

#[tauri::command]
pub async fn start_outlook_login(
    state: State<'_, AppState>,
) -> Result<(String, String, String), String> {
    let settings = state.settings();
    let client_id = settings
        .outlook_client_id
        .ok_or_else(|| "Set Outlook client ID in Settings first".to_string())?;
    calendar::exchange_device_code(&client_id).await
}

#[tauri::command]
pub async fn complete_outlook_login(
    state: State<'_, AppState>,
    device_code: String,
) -> Result<bool, String> {
    let settings = state.settings();
    let client_id = settings
        .outlook_client_id
        .ok_or_else(|| "Set Outlook client ID in Settings first".to_string())?;
    match calendar::poll_device_code(&client_id, &device_code).await {
        Ok((_access, refresh)) => {
            if let Some(r) = refresh {
                secrets::save_outlook_refresh_token(&r)?;
            }
            Ok(true)
        }
        Err(e) if e == "authorization_pending" || e == "slow_down" => Ok(false),
        Err(e) => Err(e),
    }
}

#[tauri::command]
pub fn has_outlook_token() -> bool {
    secrets::has_outlook_token()
}

#[tauri::command]
pub async fn import_outlook(
    state: State<'_, AppState>,
    timesheet_id: i64,
) -> Result<CalendarImportResult, String> {
    let settings = state.settings();
    let client_id = settings
        .outlook_client_id
        .ok_or_else(|| "Set Outlook client ID in Settings".to_string())?;
    let refresh =
        secrets::get_outlook_refresh_token().ok_or_else(|| "Outlook not connected".to_string())?;
    let (access, new_refresh) = calendar::refresh_access_token(&client_id, &refresh).await?;
    if let Some(r) = new_refresh {
        let _ = secrets::save_outlook_refresh_token(&r);
    }
    let timesheet = state.db.get_timesheet(timesheet_id)?;
    let events =
        calendar::fetch_outlook_events(&access, &timesheet.week_start, &timesheet.week_end).await?;
    let mut result = calendar::consolidate_events(
        &events,
        &timesheet.week_start,
        &timesheet.week_end,
        &settings.calendar_ignore_keywords,
        &settings.calendar_consolidate_keywords,
    );
    let ids = calendar::import_calendar(&state.db, timesheet_id, &result)?;
    let entries = state.db.list_entries(timesheet_id)?;
    result.suggestions = entries
        .into_iter()
        .filter(|e| ids.contains(&e.id))
        .collect();
    Ok(result)
}

#[tauri::command]
pub fn save_ai_api_key(api_key: String) -> Result<(), String> {
    secrets::save_ai_api_key(&api_key)
}

#[tauri::command]
pub fn has_ai_api_key() -> bool {
    secrets::has_ai_api_key()
}

#[tauri::command]
pub fn preview_ai_prompt(req: AiSuggestionRequest) -> String {
    ai::preview_prompt_only(&req)
}

#[tauri::command]
pub async fn request_ai_suggestion(
    state: State<'_, AppState>,
    req: AiSuggestionRequest,
) -> Result<AiSuggestionResult, String> {
    let settings = state.settings();
    if !settings.ai_enabled {
        return Err("AI is disabled in Settings".into());
    }
    ai::suggest(&settings.ai_base_url, &settings.ai_model, req).await
}

#[tauri::command]
pub fn parse_hours_input(input: String) -> Option<f64> {
    matching::parse_hours(&input)
}

#[tauri::command]
pub fn app_data_dir(state: State<'_, AppState>) -> String {
    state.app_data_dir.display().to_string()
}

#[allow(dead_code)]
fn _keep_map_err() {
    let _ = map_err("x");
}
