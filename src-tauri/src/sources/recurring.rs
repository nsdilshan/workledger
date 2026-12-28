use crate::db::Database;
use crate::models::*;
use crate::sources::fingerprint;
use chrono::{Datelike, Duration, NaiveDate, Weekday};

pub fn generate_for_week(
    db: &Database,
    timesheet_id: i64,
    mode_filter: Option<&str>,
) -> Result<Vec<i64>, String> {
    let days = db.get_days(timesheet_id)?;
    let templates = db.list_templates()?;
    let mut created = Vec::new();

    for template in templates.into_iter().filter(|t| t.is_active) {
        if let Some(filter) = mode_filter {
            if template.generation_mode != filter {
                continue;
            }
        }
        for day in &days {
            if day.day_type != "working" {
                continue;
            }
            let date =
                NaiveDate::parse_from_str(&day.day_date, "%Y-%m-%d").map_err(|e| e.to_string())?;
            let day_key = weekday_key(date.weekday());
            if !template.applicable_days.iter().any(|d| d == &day_key) {
                continue;
            }
            if db.is_recurring_deleted(timesheet_id, template.id, &day.day_date)? {
                continue;
            }

            let description = db
                .get_description_override(timesheet_id, template.id, &day.day_date)?
                .or_else(|| template.default_description.clone());

            let status = if template.generation_mode == "suggestion" {
                "suggested"
            } else {
                "draft"
            };

            // Keyed on the Monday, as when weeks started on Monday, so entries
            // generated back then are still recognised as duplicates.
            let monday = date - Duration::days(date.weekday().num_days_from_monday().into());
            let fp = fingerprint(&[
                "recurring",
                &template.id.to_string(),
                &day.day_date,
                &monday.to_string(),
            ]);

            let id = db.insert_entry(&TimesheetEntry {
                id: 0,
                timesheet_id,
                entry_date: day.day_date.clone(),
                project_id: template.project_id,
                project_name: template.project_name.clone(),
                redmine_issue_id: template.redmine_issue_id,
                issue_subject: template.issue_subject.clone(),
                jira_reference: None,
                activity_id: template.activity_id,
                activity_name: template.activity_name.clone(),
                hours: template.default_hours,
                description,
                source_type: "recurring".into(),
                status: status.into(),
                redmine_time_entry_id: None,
                redmine_updated_on: None,
                error_message: None,
                fingerprint: Some(fp),
                proposed_issue_subject: None,
            })?;
            // insert_entry returns existing id on duplicate fingerprint
            created.push(id);
        }
    }
    Ok(created)
}

fn weekday_key(day: Weekday) -> String {
    match day {
        Weekday::Mon => "mon",
        Weekday::Tue => "tue",
        Weekday::Wed => "wed",
        Weekday::Thu => "thu",
        Weekday::Fri => "fri",
        Weekday::Sat => "sat",
        Weekday::Sun => "sun",
    }
    .into()
}
