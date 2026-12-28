use crate::db::Database;
use crate::models::*;
use crate::sources::fingerprint;
use chrono::{DateTime, NaiveDate, Utc};
use regex::Regex;
use std::collections::HashMap;

pub fn parse_ics(content: &str) -> Result<Vec<CalendarEvent>, String> {
    let mut events = Vec::new();
    let mut current: HashMap<String, String> = HashMap::new();
    let mut in_event = false;

    for raw in content.lines() {
        let line = raw.trim_end();
        // Handle folded lines simply: lines starting with space/tab continue previous
        if line.starts_with(' ') || line.starts_with('\t') {
            continue;
        }
        if line == "BEGIN:VEVENT" {
            in_event = true;
            current.clear();
            continue;
        }
        if line == "END:VEVENT" {
            if let Some(event) = build_event(&current) {
                events.push(event);
            }
            in_event = false;
            continue;
        }
        if !in_event {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.split(';').next().unwrap_or(k).to_uppercase();
            current.insert(key, v.to_string());
        }
    }
    Ok(events)
}

fn build_event(map: &HashMap<String, String>) -> Option<CalendarEvent> {
    let start = map.get("DTSTART")?.clone();
    let end = map.get("DTEND").cloned().unwrap_or_else(|| start.clone());
    let title = map
        .get("SUMMARY")
        .cloned()
        .unwrap_or_else(|| "Untitled".into());
    let description = map.get("DESCRIPTION").cloned();
    let uid = map
        .get("UID")
        .cloned()
        .unwrap_or_else(|| format!("{start}-{title}"));
    let status = map.get("STATUS").map(|s| s.to_uppercase());
    let is_cancelled = status.as_deref() == Some("CANCELLED");
    let duration_hours = duration_hours(&start, &end).unwrap_or(0.0);
    Some(CalendarEvent {
        id: uid,
        title,
        start,
        end,
        description,
        is_cancelled,
        duration_hours,
    })
}

fn duration_hours(start: &str, end: &str) -> Option<f64> {
    let s = parse_ics_datetime(start)?;
    let e = parse_ics_datetime(end)?;
    let mins = (e - s).num_minutes() as f64;
    Some(((mins / 60.0) * 100.0).round() / 100.0)
}

fn parse_ics_datetime(value: &str) -> Option<DateTime<Utc>> {
    let v = value.trim_end_matches('Z');
    if let Ok(dt) = DateTime::parse_from_str(&format!("{v}+0000"), "%Y%m%dT%H%M%S%z") {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(d) = NaiveDate::parse_from_str(v, "%Y%m%d") {
        return d
            .and_hms_opt(0, 0, 0)
            .map(|ndt| DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc));
    }
    None
}

pub fn consolidate_events(
    events: &[CalendarEvent],
    week_start: &str,
    week_end: &str,
    ignore_keywords: &[String],
    consolidate_keywords: &[String],
) -> CalendarImportResult {
    let mut suggestions_map: HashMap<String, (f64, Vec<String>, String)> = HashMap::new();
    let mut ignored = Vec::new();
    let mut overlaps = Vec::new();
    let mut separate = Vec::new();

    let filtered: Vec<&CalendarEvent> = events
        .iter()
        .filter(|e| !e.is_cancelled)
        .filter(|e| {
            let date = event_date(&e.start);
            date.as_deref()
                .map(|d| d >= week_start && d <= week_end)
                .unwrap_or(false)
        })
        .collect();

    // Overlap detection (same day)
    for i in 0..filtered.len() {
        for j in (i + 1)..filtered.len() {
            if ranges_overlap(
                &filtered[i].start,
                &filtered[i].end,
                &filtered[j].start,
                &filtered[j].end,
            ) {
                overlaps.push(format!(
                    "{} overlaps {}",
                    filtered[i].title, filtered[j].title
                ));
            }
        }
    }

    for event in filtered {
        let title_lower = event.title.to_lowercase();
        if ignore_keywords
            .iter()
            .any(|k| title_lower.contains(&k.to_lowercase()))
        {
            ignored.push(event.title.clone());
            continue;
        }
        let date = event_date(&event.start).unwrap_or_default();
        if consolidate_keywords
            .iter()
            .any(|k| title_lower.contains(&k.to_lowercase()))
        {
            let key = format!("{date}::internal");
            let entry = suggestions_map
                .entry(key)
                .or_insert((0.0, Vec::new(), date.clone()));
            entry.0 += event.duration_hours;
            entry.1.push(event.title.clone());
        } else {
            separate.push((date, event));
        }
    }

    let mut suggestion_entries = Vec::new();
    // Placeholder entries returned for preview; actual DB insert happens in import_calendar
    for (_key, (hours, titles, date)) in suggestions_map {
        suggestion_entries.push(TimesheetEntry {
            id: 0,
            timesheet_id: 0,
            entry_date: date,
            project_id: None,
            project_name: None,
            redmine_issue_id: None,
            issue_subject: None,
            jira_reference: None,
            activity_id: None,
            activity_name: Some("Internal Discussions".into()),
            hours: Some(((hours * 100.0).round()) / 100.0),
            description: Some(format!("Meetings: {}", titles.join(", "))),
            source_type: "calendar".into(),
            status: "suggested".into(),
            redmine_time_entry_id: None,
            redmine_updated_on: None,
            error_message: None,
            fingerprint: None,
            proposed_issue_subject: None,
        });
    }
    for (date, event) in separate {
        suggestion_entries.push(TimesheetEntry {
            id: 0,
            timesheet_id: 0,
            entry_date: date,
            project_id: None,
            project_name: None,
            redmine_issue_id: None,
            issue_subject: None,
            jira_reference: None,
            activity_id: None,
            activity_name: None,
            hours: Some(event.duration_hours),
            description: Some(event.title.clone()),
            source_type: "calendar".into(),
            status: "suggested".into(),
            redmine_time_entry_id: None,
            redmine_updated_on: None,
            error_message: None,
            fingerprint: Some(fingerprint(&["calendar", &event.id])),
            proposed_issue_subject: None,
        });
    }

    CalendarImportResult {
        events: events.to_vec(),
        suggestions: suggestion_entries,
        overlaps,
        ignored,
    }
}

pub fn import_calendar(
    db: &Database,
    timesheet_id: i64,
    result: &CalendarImportResult,
) -> Result<Vec<i64>, String> {
    let mut created = Vec::new();
    for suggestion in &result.suggestions {
        let titles = suggestion.description.clone().unwrap_or_default();
        let fp = suggestion.fingerprint.clone().unwrap_or_else(|| {
            fingerprint(&[
                "calendar",
                &suggestion.entry_date,
                &titles,
                &suggestion.hours.map(|h| h.to_string()).unwrap_or_default(),
            ])
        });
        let source_id = db.insert_source_record(&SourceRecord {
            id: 0,
            timesheet_id,
            source_type: "calendar".into(),
            external_reference: Some(suggestion.entry_date.clone()),
            fingerprint: Some(fp.clone()),
            raw_data: Some(serde_json::to_string(suggestion).unwrap_or_default()),
            processing_status: "imported".into(),
        })?;
        let mut entry = suggestion.clone();
        entry.timesheet_id = timesheet_id;
        entry.fingerprint = Some(fp);
        let id = db.insert_entry(&entry)?;
        let _ = db.link_entry_source(id, source_id);
        created.push(id);
    }
    Ok(created)
}

fn event_date(start: &str) -> Option<String> {
    let re = Regex::new(r"^(\d{4})(\d{2})(\d{2})").ok()?;
    let caps = re.captures(start)?;
    Some(format!("{}-{}-{}", &caps[1], &caps[2], &caps[3]))
}

fn ranges_overlap(s1: &str, e1: &str, s2: &str, e2: &str) -> bool {
    match (
        parse_ics_datetime(s1),
        parse_ics_datetime(e1),
        parse_ics_datetime(s2),
        parse_ics_datetime(e2),
    ) {
        (Some(a), Some(b), Some(c), Some(d)) => a < d && c < b,
        _ => false,
    }
}

/// Microsoft Graph calendar fetch (device-code style token already stored).
pub async fn fetch_outlook_events(
    access_token: &str,
    week_start: &str,
    week_end: &str,
) -> Result<Vec<CalendarEvent>, String> {
    let start = format!("{week_start}T00:00:00Z");
    let end = format!("{week_end}T23:59:59Z");
    let url = format!(
        "https://graph.microsoft.com/v1.0/me/calendarView?startDateTime={}&endDateTime={}&$select=id,subject,start,end,bodyPreview,isCancelled",
        urlencoding::encode(&start),
        urlencoding::encode(&end)
    );
    let client = reqwest::Client::new();
    let resp = client
        .get(&url)
        .bearer_auth(access_token)
        .header("Prefer", "outlook.timezone=\"UTC\"")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("Microsoft Graph error: {text}"));
    }
    let v: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let mut events = Vec::new();
    for item in v["value"].as_array().cloned().unwrap_or_default() {
        let start = item["start"]["dateTime"].as_str().unwrap_or("").to_string();
        let end = item["end"]["dateTime"].as_str().unwrap_or("").to_string();
        let duration = {
            if let (Ok(s), Ok(e)) = (
                DateTime::parse_from_rfc3339(&format!("{}Z", start.trim_end_matches('Z'))),
                DateTime::parse_from_rfc3339(&format!("{}Z", end.trim_end_matches('Z'))),
            ) {
                let mins = (e - s).num_minutes() as f64;
                ((mins / 60.0) * 100.0).round() / 100.0
            } else {
                0.0
            }
        };
        // Convert Graph datetime to ICS-like compact form for reuse
        let compact = |s: &str| {
            s.replace(['-', ':'], "")
                .chars()
                .take(15)
                .collect::<String>()
        };
        events.push(CalendarEvent {
            id: item["id"].as_str().unwrap_or("").to_string(),
            title: item["subject"].as_str().unwrap_or("Untitled").to_string(),
            start: compact(&start),
            end: compact(&end),
            description: item["bodyPreview"].as_str().map(|s| s.to_string()),
            is_cancelled: item["isCancelled"].as_bool().unwrap_or(false),
            duration_hours: duration,
        });
    }
    Ok(events)
}

pub async fn exchange_device_code(client_id: &str) -> Result<(String, String, String), String> {
    // Returns (user_code, device_code, verification_uri)
    let client = reqwest::Client::new();
    let resp = client
        .post("https://login.microsoftonline.com/common/oauth2/v2.0/devicecode")
        .form(&[
            ("client_id", client_id),
            ("scope", "openid offline_access Calendars.Read User.Read"),
        ])
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let v: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    if let Some(err) = v["error"].as_str() {
        return Err(format!(
            "{err}: {}",
            v["error_description"].as_str().unwrap_or("")
        ));
    }
    Ok((
        v["user_code"].as_str().unwrap_or("").to_string(),
        v["device_code"].as_str().unwrap_or("").to_string(),
        v["verification_uri"]
            .as_str()
            .unwrap_or("https://microsoft.com/devicelogin")
            .to_string(),
    ))
}

pub async fn poll_device_code(
    client_id: &str,
    device_code: &str,
) -> Result<(String, Option<String>), String> {
    let client = reqwest::Client::new();
    let resp = client
        .post("https://login.microsoftonline.com/common/oauth2/v2.0/token")
        .form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("client_id", client_id),
            ("device_code", device_code),
        ])
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let v: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    if let Some(err) = v["error"].as_str() {
        return Err(err.to_string());
    }
    let access = v["access_token"]
        .as_str()
        .ok_or_else(|| "No access token".to_string())?
        .to_string();
    let refresh = v["refresh_token"].as_str().map(|s| s.to_string());
    Ok((access, refresh))
}

pub async fn refresh_access_token(
    client_id: &str,
    refresh_token: &str,
) -> Result<(String, Option<String>), String> {
    let client = reqwest::Client::new();
    let resp = client
        .post("https://login.microsoftonline.com/common/oauth2/v2.0/token")
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", refresh_token),
            ("scope", "openid offline_access Calendars.Read User.Read"),
        ])
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let v: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    if let Some(err) = v["error"].as_str() {
        return Err(format!(
            "{err}: {}",
            v["error_description"].as_str().unwrap_or("")
        ));
    }
    Ok((
        v["access_token"].as_str().unwrap_or("").to_string(),
        v["refresh_token"].as_str().map(|s| s.to_string()),
    ))
}
