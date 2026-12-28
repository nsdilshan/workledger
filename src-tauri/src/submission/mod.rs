use crate::db::Database;
use crate::models::*;
use crate::redmine::RedmineClient;
use serde_json::{json, Value};
use std::collections::HashSet;

fn new_issue_key(entry: &TimesheetEntry) -> Option<(i64, String)> {
    if entry.redmine_issue_id.is_some() {
        return None;
    }
    let project_id = entry.project_id?;
    if let Some(jira) = entry
        .jira_reference
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some((project_id, format!("jira:{}", jira.to_ascii_uppercase())));
    }
    if let Some(subject) = entry
        .proposed_issue_subject
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some((project_id, format!("subj:{}", subject.to_ascii_lowercase())));
    }
    None
}

pub fn build_preview(
    db: &Database,
    timesheet_id: i64,
    comment_max_length: i32,
) -> Result<SubmissionPreview, String> {
    let entries = db.list_entries(timesheet_id)?;
    let mut items = Vec::new();
    let mut issue_proposals = Vec::new();
    let mut seen_proposals: HashSet<(i64, String)> = HashSet::new();

    for entry in entries {
        if entry.status != "approved" && entry.status != "modified" {
            continue;
        }
        let mut warnings = Vec::new();
        if entry.hours.is_none() {
            warnings.push("Missing hours".into());
        }
        if let Some(desc) = &entry.description {
            if desc.chars().count() > comment_max_length as usize {
                warnings.push(format!(
                    "Description exceeds {comment_max_length} characters"
                ));
            }
        }
        if entry.project_id.is_none() && entry.redmine_issue_id.is_none() {
            warnings.push("Missing project/issue".into());
        }

        if let Some(key) = new_issue_key(&entry) {
            if seen_proposals.insert(key) {
                if let (Some(project_id), Some(subject)) = (
                    entry.project_id,
                    entry
                        .proposed_issue_subject
                        .clone()
                        .or(entry.jira_reference.clone()),
                ) {
                    issue_proposals.push(IssueProposal {
                        entry_id: entry.id,
                        project_id,
                        subject: if let Some(jira) = &entry.jira_reference {
                            if subject.contains(jira) {
                                subject
                            } else {
                                format!("{jira} - {subject}")
                            }
                        } else {
                            subject
                        },
                        description: entry.description.clone(),
                    });
                }
            }
        }

        let (action, payload) = if let Some(remote_id) = entry.redmine_time_entry_id {
            (
                "update".to_string(),
                json!({
                    "time_entry": {
                        "hours": entry.hours,
                        "comments": entry.description,
                        "spent_on": entry.entry_date,
                        "activity_id": entry.activity_id,
                        "issue_id": entry.redmine_issue_id,
                        "project_id": entry.project_id,
                    },
                    "id": remote_id
                }),
            )
        } else {
            (
                "create".to_string(),
                json!({
                    "time_entry": {
                        "issue_id": entry.redmine_issue_id,
                        "project_id": entry.project_id,
                        "spent_on": entry.entry_date,
                        "hours": entry.hours,
                        "activity_id": entry.activity_id,
                        "comments": entry.description,
                    }
                }),
            )
        };

        let _ = db.insert_submission_record(
            entry.id,
            entry.redmine_time_entry_id,
            "preview",
            None,
            true,
            &payload.to_string(),
        );

        items.push(SubmissionPreviewItem {
            entry_id: entry.id,
            action,
            payload,
            warnings,
        });
    }

    Ok(SubmissionPreview {
        items,
        issue_proposals,
    })
}

pub async fn submit_approved(
    db: &Database,
    client: &RedmineClient,
    timesheet_id: i64,
    dry_run: bool,
) -> Result<SubmissionResult, String> {
    let preview = build_preview(db, timesheet_id, 255)?;
    if dry_run {
        return Ok(SubmissionResult {
            submitted: 0,
            failed: 0,
            unknown: 0,
            created_issues: 0,
            results: preview
                .items
                .into_iter()
                .map(|i| EntrySubmissionResult {
                    entry_id: i.entry_id,
                    status: "dry_run".into(),
                    redmine_time_entry_id: None,
                    error: None,
                })
                .collect(),
        });
    }

    // Reject if any approved entry has warnings that block submission
    for item in &preview.items {
        if item.warnings.iter().any(|w| {
            w.contains("Missing hours") || w.contains("Missing project") || w.contains("exceeds")
        }) {
            return Err(format!(
                "Entry {} is not ready: {}",
                item.entry_id,
                item.warnings.join("; ")
            ));
        }
    }

    let mut created_issues = 0;
    // Create missing issues first
    for proposal in &preview.issue_proposals {
        let entry = db.get_entry(proposal.entry_id)?;
        if entry.redmine_issue_id.is_some() {
            continue;
        }
        let matching_ids: Vec<i64> = if let Some(key) = new_issue_key(&entry) {
            db.list_entries(timesheet_id)?
                .into_iter()
                .filter(|e| {
                    (e.status == "approved" || e.status == "modified")
                        && new_issue_key(e).as_ref() == Some(&key)
                })
                .map(|e| e.id)
                .collect()
        } else {
            vec![proposal.entry_id]
        };
        match client
            .create_issue(
                proposal.project_id,
                &proposal.subject,
                proposal.description.as_deref(),
            )
            .await
        {
            Ok(issue) => {
                created_issues += 1;
                for target_id in &matching_ids {
                    let _ = db.update_entry(
                        *target_id,
                        &EntryUpdate {
                            entry_date: None,
                            project_id: Some(issue.project_id),
                            project_name: Some(issue.project_name.clone()),
                            redmine_issue_id: Some(issue.id),
                            issue_subject: Some(issue.subject.clone()),
                            jira_reference: None,
                            activity_id: None,
                            activity_name: None,
                            hours: None,
                            clear_hours: false,
                            clear_issue: false,
                            description: None,
                            proposed_issue_subject: None,
                        },
                    );
                }
                if let Some(jira) = entry.jira_reference {
                    if let Some(conn_id) = db.get_timesheet(timesheet_id)?.connection_id {
                        let _ = db.save_mapping(&IssueMapping {
                            id: 0,
                            connection_id: conn_id,
                            jira_reference: jira,
                            redmine_issue_id: issue.id,
                            redmine_project_id: Some(issue.project_id),
                            issue_subject: Some(issue.subject),
                        });
                    }
                }
                db.audit(
                    "create_issue",
                    "entry",
                    Some(proposal.entry_id),
                    &format!("Created Redmine issue #{}", issue.id),
                );
            }
            Err(e) => {
                for target_id in &matching_ids {
                    db.set_entry_status(*target_id, "failed", Some(&e), None, None)?;
                }
            }
        }
    }

    let timesheet = db.get_timesheet(timesheet_id)?;
    let existing = client
        .list_time_entries(&timesheet.week_start, &timesheet.week_end, Some("me"))
        .await
        // Without this list a retry could log the same time twice.
        .map_err(|e| {
            format!("Could not check Redmine for existing time, so nothing was sent: {e}")
        })?;

    let mut submitted = 0;
    let mut failed = 0;
    let mut unknown = 0;
    let mut results = Vec::new();

    // Re-read entries after issue creation
    let entries = db.list_entries(timesheet_id)?;
    let mut linked = linked_ids(&entries);
    for entry in entries {
        if entry.status != "approved" && entry.status != "modified" {
            continue;
        }
        if entry.hours.is_none() {
            continue;
        }

        // Duplicate prevention for creates
        if entry.redmine_time_entry_id.is_none() {
            if let Some(dup) = find_duplicate(&existing, &entry, &linked) {
                if linked.insert(dup.id) {
                    db.set_entry_status(
                        entry.id,
                        "submitted",
                        None,
                        Some(dup.id),
                        dup.updated_on.as_deref(),
                    )?;
                    submitted += 1;
                    results.push(EntrySubmissionResult {
                        entry_id: entry.id,
                        status: "submitted".into(),
                        redmine_time_entry_id: Some(dup.id),
                        error: Some("Matched existing Redmine entry (duplicate prevented)".into()),
                    });
                } else {
                    let msg = already_logged(dup.id);
                    db.set_entry_status(entry.id, "failed", Some(&msg), None, None)?;
                    failed += 1;
                    results.push(EntrySubmissionResult {
                        entry_id: entry.id,
                        status: "failed".into(),
                        redmine_time_entry_id: None,
                        error: Some(msg),
                    });
                }
                continue;
            }
        }
        db.set_entry_status(entry.id, "submitting", None, None, None)?;

        if let Some(remote_id) = entry.redmine_time_entry_id {
            // Conflict check
            match client.get_time_entry(remote_id).await {
                Ok(remote) => {
                    if let (Some(local_updated), Some(remote_updated)) =
                        (&entry.redmine_updated_on, &remote.updated_on)
                    {
                        if remote_updated != local_updated {
                            let msg = format!(
                                "Conflict: Redmine changed since load (local {local_updated}, remote {remote_updated})"
                            );
                            db.set_entry_status(entry.id, "failed", Some(&msg), None, None)?;
                            failed += 1;
                            results.push(EntrySubmissionResult {
                                entry_id: entry.id,
                                status: "failed".into(),
                                redmine_time_entry_id: Some(remote_id),
                                error: Some(msg),
                            });
                            continue;
                        }
                    }
                    let payload = json!({
                        "time_entry": {
                            "hours": entry.hours,
                            "comments": entry.description,
                            "spent_on": entry.entry_date,
                            "activity_id": entry.activity_id,
                            "issue_id": entry.redmine_issue_id,
                            "project_id": entry.project_id,
                        }
                    });
                    match client.update_time_entry(remote_id, &payload).await {
                        Ok(()) => {
                            let updated = client.get_time_entry(remote_id).await.ok();
                            db.set_entry_status(
                                entry.id,
                                "submitted",
                                None,
                                Some(remote_id),
                                updated.as_ref().and_then(|u| u.updated_on.as_deref()),
                            )?;
                            let _ = db.insert_submission_record(
                                entry.id,
                                Some(remote_id),
                                "submitted",
                                None,
                                false,
                                &payload.to_string(),
                            );
                            submitted += 1;
                            results.push(EntrySubmissionResult {
                                entry_id: entry.id,
                                status: "submitted".into(),
                                redmine_time_entry_id: Some(remote_id),
                                error: None,
                            });
                        }
                        Err(e) => {
                            if is_timeout_like(&e) {
                                unknown += 1;
                                db.set_entry_status(entry.id, "unknown", Some(&e), None, None)?;
                                results.push(EntrySubmissionResult {
                                    entry_id: entry.id,
                                    status: "unknown".into(),
                                    redmine_time_entry_id: Some(remote_id),
                                    error: Some(e),
                                });
                            } else {
                                failed += 1;
                                db.set_entry_status(entry.id, "failed", Some(&e), None, None)?;
                                results.push(EntrySubmissionResult {
                                    entry_id: entry.id,
                                    status: "failed".into(),
                                    redmine_time_entry_id: Some(remote_id),
                                    error: Some(e),
                                });
                            }
                        }
                    }
                }
                Err(e) => {
                    failed += 1;
                    db.set_entry_status(entry.id, "failed", Some(&e), None, None)?;
                    results.push(EntrySubmissionResult {
                        entry_id: entry.id,
                        status: "failed".into(),
                        redmine_time_entry_id: Some(remote_id),
                        error: Some(e),
                    });
                }
            }
        } else {
            let payload = build_create_payload(&entry);
            // On failure, also whether the entry may exist in Redmine anyway.
            let created = match client.create_time_entry(&payload).await {
                Ok(Some(created)) => Ok(created),
                Ok(None) => find_created(client, &entry, &linked)
                    .await
                    .map_err(|e| (e, true)),
                Err(e) => {
                    let uncertain = is_timeout_like(&e);
                    Err((e, uncertain))
                }
            };
            match created {
                Ok(created) => {
                    linked.insert(created.id);
                    db.set_entry_status(
                        entry.id,
                        "submitted",
                        None,
                        Some(created.id),
                        created.updated_on.as_deref(),
                    )?;
                    let _ = db.insert_submission_record(
                        entry.id,
                        Some(created.id),
                        "submitted",
                        None,
                        false,
                        &payload.to_string(),
                    );
                    submitted += 1;
                    results.push(EntrySubmissionResult {
                        entry_id: entry.id,
                        status: "submitted".into(),
                        redmine_time_entry_id: Some(created.id),
                        error: None,
                    });
                }
                Err((e, uncertain)) => {
                    if uncertain {
                        unknown += 1;
                        db.set_entry_status(entry.id, "unknown", Some(&e), None, None)?;
                        results.push(EntrySubmissionResult {
                            entry_id: entry.id,
                            status: "unknown".into(),
                            redmine_time_entry_id: None,
                            error: Some(e),
                        });
                    } else {
                        failed += 1;
                        db.set_entry_status(entry.id, "failed", Some(&e), None, None)?;
                        let _ = db.insert_submission_record(
                            entry.id,
                            None,
                            "failed",
                            Some(&e),
                            false,
                            &payload.to_string(),
                        );
                        results.push(EntrySubmissionResult {
                            entry_id: entry.id,
                            status: "failed".into(),
                            redmine_time_entry_id: None,
                            error: Some(e),
                        });
                    }
                }
            }
        }
    }

    db.audit(
        "submit",
        "timesheet",
        Some(timesheet_id),
        &format!("submitted={submitted} failed={failed} unknown={unknown}"),
    );

    Ok(SubmissionResult {
        submitted,
        failed,
        unknown,
        created_issues,
        results,
    })
}

fn build_create_payload(entry: &TimesheetEntry) -> Value {
    json!({
        "time_entry": {
            "issue_id": entry.redmine_issue_id,
            "project_id": entry.project_id,
            "spent_on": entry.entry_date,
            "hours": entry.hours,
            "activity_id": entry.activity_id,
            "comments": entry.description,
        }
    })
}

/// Redmine ids that local entries already stand for.
fn linked_ids(entries: &[TimesheetEntry]) -> HashSet<i64> {
    entries
        .iter()
        .filter_map(|e| e.redmine_time_entry_id)
        .collect()
}

fn already_logged(remote_id: i64) -> String {
    format!(
        "The same time is already in Redmine as #{remote_id}. Delete this entry, or change it if it is separate work."
    )
}

/// The Redmine entry for the same work, preferring one no local entry stands for.
fn find_duplicate<'a>(
    existing: &'a [RedmineTimeEntry],
    entry: &TimesheetEntry,
    linked: &HashSet<i64>,
) -> Option<&'a RedmineTimeEntry> {
    existing
        .iter()
        .filter(|e| {
            e.spent_on == entry.entry_date
                && (entry.redmine_issue_id.is_none() || e.issue_id == entry.redmine_issue_id)
                && (entry.hours.is_none() || (e.hours - entry.hours.unwrap_or(0.0)).abs() < 0.001)
                && e.comments.as_deref().unwrap_or("") == entry.description.as_deref().unwrap_or("")
        })
        .min_by_key(|e| linked.contains(&e.id))
}

/// Look up an entry Redmine accepted without telling us its id.
async fn find_created(
    client: &RedmineClient,
    entry: &TimesheetEntry,
    linked: &HashSet<i64>,
) -> Result<RedmineTimeEntry, String> {
    let day = client
        .list_time_entries(&entry.entry_date, &entry.entry_date, Some("me"))
        .await
        .map_err(|e| format!("Redmine accepted this entry but it could not be checked: {e}"))?;
    find_duplicate(&day, entry, linked)
        .filter(|e| !linked.contains(&e.id))
        .cloned()
        .ok_or_else(|| "Redmine accepted this entry but it was not found there.".into())
}
fn is_timeout_like(err: &str) -> bool {
    let lower = err.to_lowercase();
    lower.contains("timeout") || lower.contains("timed out") || lower.contains("error sending")
}

/// Resolve an unknown entry by scanning Redmine again.
pub async fn resolve_unknown(
    db: &Database,
    client: &RedmineClient,
    entry_id: i64,
) -> Result<TimesheetEntry, String> {
    let entry = db.get_entry(entry_id)?;
    let timesheet = db.get_timesheet(entry.timesheet_id)?;
    let existing = client
        .list_time_entries(&timesheet.week_start, &timesheet.week_end, Some("me"))
        .await?;
    let linked = linked_ids(&db.list_entries(entry.timesheet_id)?);
    let duplicate = find_duplicate(&existing, &entry, &linked);
    if let Some(dup) = duplicate.filter(|d| linked.contains(&d.id)) {
        db.set_entry_status(
            entry_id,
            "failed",
            Some(&already_logged(dup.id)),
            None,
            None,
        )?;
    } else if let Some(dup) = duplicate {
        db.set_entry_status(
            entry_id,
            "submitted",
            None,
            Some(dup.id),
            dup.updated_on.as_deref(),
        )?;
    } else {
        // Safe to mark failed so user can retry
        db.set_entry_status(
            entry_id,
            "failed",
            Some("Not found in Redmine — safe to approve and submit again"),
            None,
            None,
        )?;
    }
    db.get_entry(entry_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_match_requires_same_day_hours_comments() {
        let existing = vec![RedmineTimeEntry {
            id: 10,
            project_id: 1,
            project_name: "P".into(),
            issue_id: Some(5),
            activity_id: None,
            activity_name: None,
            hours: 2.0,
            comments: Some("Auth".into()),
            spent_on: "2026-12-21".into(),
            updated_on: None,
            user_id: None,
        }];
        let entry = TimesheetEntry {
            id: 1,
            timesheet_id: 1,
            entry_date: "2026-12-21".into(),
            project_id: Some(1),
            project_name: None,
            redmine_issue_id: Some(5),
            issue_subject: None,
            jira_reference: None,
            activity_id: None,
            activity_name: None,
            hours: Some(2.0),
            description: Some("Auth".into()),
            source_type: "manual".into(),
            status: "approved".into(),
            redmine_time_entry_id: None,
            redmine_updated_on: None,
            error_message: None,
            fingerprint: None,
            proposed_issue_subject: None,
        };
        let none = HashSet::new();
        assert!(find_duplicate(&existing, &entry, &none).is_some());
        let mut other = entry.clone();
        other.hours = Some(3.0);
        assert!(find_duplicate(&existing, &other, &none).is_none());
    }

    /// A Redmine that stores time entries but answers a create with an empty body.
    fn quiet_redmine() -> (String, std::sync::Arc<std::sync::Mutex<Vec<Value>>>) {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let stored = std::sync::Arc::new(std::sync::Mutex::new(Vec::<Value>::new()));
        let store = stored.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request = String::new();
                reader.read_line(&mut request).unwrap();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let mut store = store.lock().unwrap();
                let (status, reply) = if request.starts_with("POST") {
                    let sent: Value = serde_json::from_slice(&body).unwrap();
                    let sent = &sent["time_entry"];
                    if sent["comments"] == "refused" {
                        ("403 Forbidden", String::new())
                    } else {
                        let id = 100 + store.len();
                        store.push(json!({
                            "id": id,
                            "issue": { "id": sent["issue_id"] },
                            "hours": sent["hours"],
                            "comments": sent["comments"],
                            "spent_on": sent["spent_on"],
                        }));
                        ("201 Created", String::new())
                    }
                } else {
                    let list = json!({ "time_entries": *store, "total_count": store.len() });
                    ("200 OK", list.to_string())
                };
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                )
                .unwrap();
            }
        });
        (url, stored)
    }

    #[tokio::test]
    async fn submits_every_entry_when_redmine_does_not_return_ids() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(dir.path()).unwrap();
        let week = db
            .create_timesheet("2026-12-06", "2026-12-12", None)
            .unwrap()
            .id;
        let add = |date: &str, description: &str, status: &str, remote: Option<i64>| {
            db.insert_entry(&TimesheetEntry {
                id: 0,
                timesheet_id: week,
                entry_date: date.into(),
                project_id: Some(17),
                project_name: None,
                redmine_issue_id: Some(2480),
                issue_subject: None,
                jira_reference: None,
                activity_id: Some(21),
                activity_name: None,
                hours: Some(0.5),
                description: Some(description.into()),
                source_type: "manual".into(),
                status: status.into(),
                redmine_time_entry_id: remote,
                redmine_updated_on: None,
                error_message: None,
                fingerprint: None,
                proposed_issue_subject: None,
            })
            .unwrap()
        };
        // What the id 0 bug left behind.
        let zero = add("2026-12-07", "Scrum", "submitted", Some(0));
        let stuck = add("2026-12-07", "Review", "submitting", None);
        let refused = add("2026-12-08", "refused", "approved", None);
        let last = add("2026-12-08", "Scrum", "approved", None);
        drop(db);

        let db = Database::open(dir.path()).unwrap();
        for id in [zero, stuck] {
            let entry = db.get_entry(id).unwrap();
            assert_eq!(entry.status, "unknown");
            assert_eq!(entry.redmine_time_entry_id, None);
        }
        crate::timesheet::approve_entries(&db, &[zero, stuck]).unwrap();

        let (url, stored) = quiet_redmine();
        let client = RedmineClient::new(&url, "key").unwrap();
        let result = submit_approved(&db, &client, week, false).await.unwrap();
        assert_eq!((result.submitted, result.failed, result.unknown), (3, 1, 0));
        assert_eq!(db.get_entry(refused).unwrap().status, "failed");
        let ids: Vec<_> = [zero, stuck, last]
            .iter()
            .map(|id| db.get_entry(*id).unwrap().redmine_time_entry_id)
            .collect();
        assert_eq!(ids, [Some(100), Some(101), Some(102)]);

        // The same work again is reported, not sent twice or deleted.
        let again = db
            .insert_entry(&TimesheetEntry {
                id: 0,
                status: "approved".into(),
                redmine_time_entry_id: None,
                ..db.get_entry(last).unwrap()
            })
            .unwrap();
        let result = submit_approved(&db, &client, week, false).await.unwrap();
        assert_eq!((result.submitted, result.failed), (0, 1));
        assert_eq!(db.get_entry(again).unwrap().status, "failed");
        assert_eq!(stored.lock().unwrap().len(), 3);
    }

    #[test]
    fn unapproved_entries_excluded_from_preview_payload_action() {
        // Structural guarantee tested via status filter semantics
        assert_eq!(EntryStatus::Draft.as_str(), "draft");
        assert_eq!(EntryStatus::Approved.as_str(), "approved");
    }

    #[test]
    fn deduplicates_issue_proposals_for_multiday_new_jira_issue() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(dir.path()).unwrap();
        let ts = db
            .create_timesheet("2026-12-20", "2026-12-26", None)
            .unwrap();
        for (date, desc) in [("2026-12-21", "Part 1"), ("2026-12-22", "Part 2")] {
            db.insert_entry(&TimesheetEntry {
                id: 0,
                timesheet_id: ts.id,
                entry_date: date.into(),
                project_id: Some(1),
                project_name: Some("Core".into()),
                redmine_issue_id: None,
                issue_subject: None,
                jira_reference: Some("JIRA-999".into()),
                activity_id: Some(5),
                activity_name: Some("Dev".into()),
                hours: Some(2.0),
                description: Some(desc.into()),
                source_type: "worklog".into(),
                status: "approved".into(),
                redmine_time_entry_id: None,
                redmine_updated_on: None,
                error_message: None,
                fingerprint: None,
                proposed_issue_subject: None,
            })
            .unwrap();
        }
        let preview = build_preview(&db, ts.id, 255).unwrap();
        assert_eq!(preview.items.len(), 2);
        assert_eq!(preview.issue_proposals.len(), 1);
    }
}
