use crate::db::Database;
use crate::models::{EntryUpdate, IssueMapping, MatchResult, RedmineIssue, TimesheetEntry};
use crate::redmine::RedmineClient;
use regex::Regex;

/// Extract a JIRA-style reference such as PROJ-0021 from text.
pub fn extract_jira_reference(text: &str) -> Option<String> {
    let re = Regex::new(r"(?i)\b([A-Z][A-Z0-9]+-\d+)\b").ok()?;
    re.captures(text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_uppercase())
}

/// Exact whole-token match: PROJ-0021 must not match PROJ-00210.
pub fn subject_contains_exact_reference(subject: &str, reference: &str) -> bool {
    let re = match Regex::new(&format!(
        r"(?i)(^|[^A-Za-z0-9]){}($|[^A-Za-z0-9])",
        regex::escape(reference)
    )) {
        Ok(r) => r,
        Err(_) => return false,
    };
    re.is_match(subject)
}

pub async fn match_reference(
    db: &Database,
    client: &RedmineClient,
    connection_id: i64,
    reference: &str,
) -> Result<MatchResult, String> {
    let reference = reference.trim().to_uppercase();
    if reference.is_empty() {
        return Ok(MatchResult {
            jira_reference: reference,
            status: "empty".into(),
            issue: None,
            candidates: vec![],
        });
    }

    if let Some(mapping) = db.get_mapping(connection_id, &reference)? {
        if let Ok(issue) = client.get_issue(mapping.redmine_issue_id).await {
            return Ok(MatchResult {
                jira_reference: reference,
                status: "mapped".into(),
                issue: Some(issue),
                candidates: vec![],
            });
        }
    }

    let candidates = client.search_issues(None, &reference).await?;
    let exact: Vec<RedmineIssue> = candidates
        .into_iter()
        .filter(|i| subject_contains_exact_reference(&i.subject, &reference))
        .collect();

    match exact.len() {
        0 => Ok(MatchResult {
            jira_reference: reference,
            status: "missing".into(),
            issue: None,
            candidates: vec![],
        }),
        1 => {
            let issue = exact.into_iter().next().unwrap();
            let _ = db.save_mapping(&IssueMapping {
                id: 0,
                connection_id,
                jira_reference: reference.clone(),
                redmine_issue_id: issue.id,
                redmine_project_id: Some(issue.project_id),
                issue_subject: Some(issue.subject.clone()),
            });
            Ok(MatchResult {
                jira_reference: reference,
                status: "matched".into(),
                issue: Some(issue),
                candidates: vec![],
            })
        }
        _ => Ok(MatchResult {
            jira_reference: reference,
            status: "ambiguous".into(),
            issue: None,
            candidates: exact,
        }),
    }
}

/// Apply a match result to a timesheet entry. Returns true when an issue was linked.
pub fn apply_match_to_entry(
    db: &Database,
    entry: &TimesheetEntry,
    reference: &str,
    result: &MatchResult,
) -> Result<bool, String> {
    match result.status.as_str() {
        "matched" | "mapped" => {
            if let Some(issue) = &result.issue {
                db.update_entry(
                    entry.id,
                    &EntryUpdate {
                        entry_date: None,
                        project_id: Some(issue.project_id),
                        project_name: Some(issue.project_name.clone()),
                        redmine_issue_id: Some(issue.id),
                        issue_subject: Some(issue.subject.clone()),
                        jira_reference: Some(reference.to_string()),
                        activity_id: None,
                        activity_name: None,
                        hours: None,
                        clear_hours: false,
                        clear_issue: false,
                        description: None,
                        proposed_issue_subject: None,
                    },
                )?;
                return Ok(true);
            }
        }
        "missing" => {
            let subject = entry
                .description
                .clone()
                .unwrap_or_else(|| reference.to_string());
            db.update_entry(
                entry.id,
                &EntryUpdate {
                    entry_date: None,
                    project_id: None,
                    project_name: None,
                    redmine_issue_id: None,
                    issue_subject: None,
                    jira_reference: Some(reference.to_string()),
                    activity_id: None,
                    activity_name: None,
                    hours: None,
                    clear_hours: false,
                    clear_issue: false,
                    description: None,
                    proposed_issue_subject: Some(format!("{reference} - {subject}")),
                },
            )?;
        }
        _ => {}
    }
    Ok(false)
}

pub fn parse_hours(input: &str) -> Option<f64> {
    let s = input.trim().to_lowercase().replace(',', ".");
    if s.is_empty() {
        return None;
    }
    // 2:30
    if let Some((h, m)) = s.split_once(':') {
        let hours: f64 = h.parse().ok()?;
        let mins: f64 = m.parse().ok()?;
        return Some(((hours + mins / 60.0) * 100.0).round() / 100.0);
    }
    // 2h30 / 2h30m / 2h 30m / 30m / 2h
    let re = Regex::new(r"^(?:(\d+(?:\.\d+)?)\s*h(?:ours?)?)?\s*(?:(\d+)\s*m?(?:in(?:utes?)?)?)?$")
        .ok()?;
    if let Some(caps) = re.captures(&s) {
        if caps.get(1).is_some() || caps.get(2).is_some() {
            let hours: f64 = caps
                .get(1)
                .and_then(|m| m.as_str().parse().ok())
                .unwrap_or(0.0);
            let mins: f64 = caps
                .get(2)
                .and_then(|m| m.as_str().parse().ok())
                .unwrap_or(0.0);
            // Require at least one unit marker so bare "30" is not treated as minutes
            // when hours group was absent — handled by the plain-number path below.
            if caps.get(1).is_some() || s.contains('m') {
                return Some(((hours + mins / 60.0) * 100.0).round() / 100.0);
            }
        }
    }
    // plain number optionally ending with h
    let plain = s.trim_end_matches('h').trim();
    plain
        .parse::<f64>()
        .ok()
        .map(|v| (v * 100.0).round() / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_reference_does_not_match_prefix() {
        assert!(subject_contains_exact_reference(
            "PROJ-0021 - Authentication",
            "PROJ-0021"
        ));
        assert!(!subject_contains_exact_reference(
            "PROJ-00210 - Other",
            "PROJ-0021"
        ));
        assert!(subject_contains_exact_reference(
            "[PROJ-0021] Auth",
            "PROJ-0021"
        ));
    }

    #[test]
    fn parse_hours_formats() {
        assert_eq!(parse_hours("2"), Some(2.0));
        assert_eq!(parse_hours("1.5"), Some(1.5));
        assert_eq!(parse_hours("2h30"), Some(2.5));
        assert_eq!(parse_hours("45m"), Some(0.75));
        assert_eq!(parse_hours("2:30"), Some(2.5));
        assert_eq!(parse_hours(""), None);
    }

    #[test]
    fn extract_reference() {
        assert_eq!(
            extract_jira_reference("Worked on PROJ-0021 today"),
            Some("PROJ-0021".into())
        );
    }
}
