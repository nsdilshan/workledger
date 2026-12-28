use crate::db::Database;
use crate::models::*;
use crate::sources::fingerprint;
use std::fs;
use std::path::Path;

pub fn scan_inbox(dir: &Path) -> Result<Vec<(String, InboxItem)>, String> {
    if !dir.exists() {
        return Ok(vec![]);
    }
    let mut items = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        // Support single object or array
        if let Ok(item) = serde_json::from_str::<InboxItem>(&text) {
            items.push((path.display().to_string(), item));
        } else if let Ok(list) = serde_json::from_str::<Vec<InboxItem>>(&text) {
            for item in list {
                items.push((path.display().to_string(), item));
            }
        }
    }
    Ok(items)
}

pub fn import_inbox(db: &Database, timesheet_id: i64, dir: &Path) -> Result<Vec<i64>, String> {
    let items = scan_inbox(dir)?;
    let timesheet = db.get_timesheet(timesheet_id)?;
    let mut created = Vec::new();

    for (path, item) in items {
        if item.date < timesheet.week_start || item.date > timesheet.week_end {
            continue;
        }
        let fp = fingerprint(&[
            "inbox",
            &item.source,
            &item.external_id,
            &item.date,
            item.description.as_deref().unwrap_or(""),
        ]);
        let source_id = db.insert_source_record(&SourceRecord {
            id: 0,
            timesheet_id,
            source_type: "inbox".into(),
            external_reference: Some(format!("{}:{}", item.source, item.external_id)),
            fingerprint: Some(fp.clone()),
            raw_data: Some(serde_json::to_string(&item).unwrap_or_default()),
            processing_status: "imported".into(),
        })?;

        let id = db.insert_entry(&TimesheetEntry {
            id: 0,
            timesheet_id,
            entry_date: item.date,
            project_id: None,
            project_name: item.project_hint,
            redmine_issue_id: None,
            issue_subject: None,
            jira_reference: item.reference,
            activity_id: None,
            activity_name: None,
            hours: item.hours,
            description: item.description,
            source_type: "inbox".into(),
            status: "suggested".into(),
            redmine_time_entry_id: None,
            redmine_updated_on: None,
            error_message: None,
            fingerprint: Some(fp),
            proposed_issue_subject: None,
        })?;
        let _ = db.link_entry_source(id, source_id);
        created.push(id);

        // Move processed file aside
        let processed = dir.join("processed");
        let _ = fs::create_dir_all(&processed);
        if let Some(name) = Path::new(&path).file_name() {
            let _ = fs::rename(&path, processed.join(name));
        }
    }
    Ok(created)
}
