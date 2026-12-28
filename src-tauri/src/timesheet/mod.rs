use crate::db::Database;
use crate::models::*;
use crate::redmine::RedmineClient;
use chrono::{Datelike, Duration, NaiveDate, Weekday};

pub fn week_bounds_for(date: NaiveDate) -> WeekBounds {
    let start = date - Duration::days(date.weekday().num_days_from_sunday().into());
    let end = start + Duration::days(6);
    WeekBounds { start, end }
}

pub fn open_or_create_week(
    db: &Database,
    date: &str,
    connection_id: Option<i64>,
) -> Result<WeekSnapshot, String> {
    let parsed = NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(|e| e.to_string())?;
    let bounds = week_bounds_for(parsed);
    let week_start = bounds.start.format("%Y-%m-%d").to_string();
    let week_end = bounds.end.format("%Y-%m-%d").to_string();
    let timesheet = db.create_timesheet(&week_start, &week_end, connection_id)?;
    snapshot(db, timesheet.id)
}

pub fn snapshot(db: &Database, timesheet_id: i64) -> Result<WeekSnapshot, String> {
    let timesheet = db.get_timesheet(timesheet_id)?;
    let days = db.get_days(timesheet_id)?;
    let entries = db.list_entries(timesheet_id)?;
    let unresolved: Vec<_> = entries
        .iter()
        .filter(|e| e.status != "suggested")
        .filter(|e| {
            e.hours.is_none()
                || e.error_message.is_some()
                || (e.redmine_issue_id.is_none()
                    && e.jira_reference.is_some()
                    && e.status != "submitted")
                || e.status == "failed"
                || e.status == "unknown"
        })
        .cloned()
        .collect();

    let mut totals_by_day = Vec::new();
    let mut total_hours = 0.0;
    for day in &days {
        let hours: f64 = entries
            .iter()
            .filter(|e| e.entry_date == day.day_date && e.status != "suggested")
            .filter_map(|e| e.hours)
            .sum();
        total_hours += hours;
        totals_by_day.push(DaySummary {
            date: day.day_date.clone(),
            hours: (hours * 100.0).round() / 100.0,
            day_type: day.day_type.clone(),
        });
    }

    Ok(WeekSnapshot {
        timesheet,
        days,
        entries,
        unresolved,
        totals_by_day,
        total_hours: (total_hours * 100.0).round() / 100.0,
    })
}

pub async fn refresh_redmine_entries(
    db: &Database,
    client: &RedmineClient,
    timesheet_id: i64,
) -> Result<WeekSnapshot, String> {
    let timesheet = db.get_timesheet(timesheet_id)?;
    let remote = client
        .list_time_entries(&timesheet.week_start, &timesheet.week_end, Some("me"))
        .await?;
    let mut issue_ids: Vec<i64> = remote.iter().filter_map(|e| e.issue_id).collect();
    issue_ids.sort_unstable();
    issue_ids.dedup();
    // Titles are display-only, so a failed lookup must not block the refresh.
    let subjects = client.issue_subjects(&issue_ids).await.unwrap_or_else(|e| {
        tracing::warn!("Could not load issue titles: {e}");
        Default::default()
    });
    db.upsert_redmine_entries(timesheet_id, &remote, &subjects)?;
    db.audit(
        "refresh_redmine",
        "timesheet",
        Some(timesheet_id),
        &format!("Loaded {} remote entries", remote.len()),
    );
    snapshot(db, timesheet_id)
}

pub fn build_report(db: &Database, timesheet_id: i64) -> Result<WeeklyReport, String> {
    let snap = snapshot(db, timesheet_id)?;
    let mut by_project: std::collections::HashMap<(Option<i64>, String), f64> =
        std::collections::HashMap::new();
    let mut submitted = 0.0;
    let mut draft = 0.0;
    for e in snap.entries.iter().filter(|e| e.status != "suggested") {
        let h = e.hours.unwrap_or(0.0);
        if e.status == "submitted" {
            submitted += h;
        } else {
            draft += h;
        }
        let key = (
            e.project_id,
            e.project_name
                .clone()
                .unwrap_or_else(|| "Unassigned".into()),
        );
        *by_project.entry(key).or_default() += h;
    }
    Ok(WeeklyReport {
        week_start: snap.timesheet.week_start,
        week_end: snap.timesheet.week_end,
        total_hours: snap.total_hours,
        submitted_hours: (submitted * 100.0).round() / 100.0,
        draft_hours: (draft * 100.0).round() / 100.0,
        by_day: snap.totals_by_day,
        by_project: by_project
            .into_iter()
            .map(|((project_id, project_name), hours)| ProjectSummary {
                project_id,
                project_name,
                hours: (hours * 100.0).round() / 100.0,
            })
            .collect(),
    })
}

/// Add a suggestion to the week as a new draft. The suggestion itself is kept,
/// and no other entry is touched.
pub fn accept_suggestion(db: &Database, entry_id: i64) -> Result<TimesheetEntry, String> {
    let entry = db.get_entry(entry_id)?;
    if entry.status != "suggested" {
        return Ok(entry);
    }
    // insert_entry returns the existing draft when this was already accepted.
    let id = db.insert_entry(&TimesheetEntry {
        id: 0,
        status: "draft".into(),
        fingerprint: Some(accepted_fingerprint(entry_id)),
        ..entry
    })?;
    db.get_entry(id)
}

/// Links an accepted draft to its suggestion. `isApplied` in entries.ts reads it.
pub fn accepted_fingerprint(suggestion_id: i64) -> String {
    format!("accepted:{suggestion_id}")
}

pub fn approve_entries(db: &Database, entry_ids: &[i64]) -> Result<(), String> {
    for id in entry_ids {
        let entry = db.get_entry(*id)?;
        if entry.hours.is_none() {
            return Err(format!(
                "Entry {id} is missing hours and cannot be approved"
            ));
        }
        if entry.status == "suggested" {
            return Err(format!(
                "Entry {id} is still a suggestion — accept it first"
            ));
        }
        if entry.status == "submitted" {
            continue;
        }
        let next = if entry.redmine_time_entry_id.is_some() {
            "modified"
        } else {
            "approved"
        };
        // For modified, keep modified; for draft/failed/unknown -> approved
        let status = if entry.status == "modified" {
            "modified"
        } else {
            next
        };
        db.set_entry_status(*id, status, None, None, None)?;
        db.audit("approve", "entry", Some(*id), status);
    }
    Ok(())
}

#[allow(dead_code)]
pub fn weekday_short(date: NaiveDate) -> &'static str {
    match date.weekday() {
        Weekday::Mon => "Mon",
        Weekday::Tue => "Tue",
        Weekday::Wed => "Wed",
        Weekday::Thu => "Thu",
        Weekday::Fri => "Fri",
        Weekday::Sat => "Sat",
        Weekday::Sun => "Sun",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepting_a_suggestion_adds_a_draft_and_changes_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(dir.path()).unwrap();
        let week = db
            .create_timesheet("2026-12-20", "2026-12-26", None)
            .unwrap()
            .id;
        let add = |date: &str, status: &str| {
            db.insert_entry(&TimesheetEntry {
                id: 0,
                timesheet_id: week,
                entry_date: date.into(),
                project_id: Some(1),
                project_name: Some("P".into()),
                redmine_issue_id: Some(7),
                issue_subject: Some("Scrum".into()),
                jira_reference: None,
                activity_id: Some(5),
                activity_name: Some("Meeting".into()),
                hours: Some(1.0),
                description: Some("Same work".into()),
                source_type: "recurring".into(),
                status: status.into(),
                redmine_time_entry_id: None,
                redmine_updated_on: None,
                error_message: None,
                fingerprint: None,
                proposed_issue_subject: None,
            })
            .unwrap()
        };
        let existing = add("2026-12-21", "draft");
        let monday = add("2026-12-21", "suggested");
        let tuesday = add("2026-12-22", "suggested");
        let before = snapshot(&db, week).unwrap();
        assert_eq!(before.total_hours, 1.0);
        assert!(before.unresolved.is_empty());

        let accepted = accept_suggestion(&db, monday).unwrap();
        assert_eq!(accepted.status, "draft");
        assert_eq!(accept_suggestion(&db, monday).unwrap().id, accepted.id);

        let status = |id| db.get_entry(id).unwrap().status;
        assert_eq!(status(existing), "draft");
        assert_eq!(status(monday), "suggested");
        assert_eq!(status(tuesday), "suggested");
        let after = snapshot(&db, week).unwrap();
        assert_eq!(after.entries.len(), 4);
        assert_eq!(after.total_hours, 2.0);
    }

    #[test]
    fn weeks_run_sunday_to_saturday() {
        let day = |d| NaiveDate::from_ymd_opt(2026, 12, d).unwrap();
        for d in [20, 21, 26] {
            let bounds = week_bounds_for(day(d));
            assert_eq!((bounds.start, bounds.end), (day(20), day(26)));
        }
    }
}
