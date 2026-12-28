use crate::db::Database;
use crate::matching::{extract_jira_reference, parse_hours};
use crate::models::*;
use crate::sources::fingerprint;
use crate::timesheet::week_bounds_for;
use calamine::Data;
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use std::collections::{BTreeMap, HashSet};

const DATE_COLUMNS: &[&str] = &["date", "entry_date", "day"];
const DESCRIPTION_COLUMNS: &[&str] = &["description", "desc", "task", "comments"];
const HOURS_COLUMNS: &[&str] = &["hours", "time", "duration"];
const REFERENCE_COLUMNS: &[&str] = &["reference", "jira", "issue", "ticket"];

/// Parse a work log by file extension. `default_week_start` applies to day
/// headers in text files that come before any `WEEK:` line.
pub fn parse_file(
    file_name: &str,
    bytes: &[u8],
    default_week_start: Option<NaiveDate>,
) -> Result<WorklogImportResult, String> {
    let extension = file_name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_lowercase())
        .unwrap_or_default();
    let parsed = match extension.as_str() {
        "txt" => parse_txt(&decode_text(bytes)?, default_week_start),
        "csv" => parse_csv(&decode_text(bytes)?)?,
        "xlsx" => parse_xlsx(bytes)?,
        _ => return Err("Unsupported file type. Use a .txt, .csv or .xlsx file.".into()),
    };
    if parsed.lines.is_empty() {
        return Err(format!("{file_name} has no work log lines."));
    }
    Ok(parsed)
}

/// Notepad can save as UTF-8 (with or without BOM) or UTF-16.
fn decode_text(bytes: &[u8]) -> Result<String, String> {
    let utf16 = |rest: &[u8], to_unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest
            .chunks_exact(2)
            .map(|pair| to_unit([pair[0], pair[1]]))
            .collect();
        String::from_utf16(&units).map_err(|_| "The file is not valid UTF-16 text.".to_string())
    };
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return utf16(rest, u16::from_le_bytes);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return utf16(rest, u16::from_be_bytes);
    }
    let rest = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8(rest.to_vec())
        .map_err(|_| "The file is not readable text. Save it as UTF-8 and try again.".to_string())
}

enum DayHeader {
    Weekday(Weekday),
    Date(NaiveDate, Option<Weekday>),
}

pub fn parse_txt(content: &str, default_week_start: Option<NaiveDate>) -> WorklogImportResult {
    let mut week_start = default_week_start;
    let mut seen_days: HashSet<Weekday> = HashSet::new();
    let mut current_day: Option<Weekday> = None;
    let mut current_date: Option<NaiveDate> = None;
    let mut lines = Vec::new();

    for (idx, raw_line) in content.lines().enumerate() {
        let trimmed = raw_line.trim();
        // "# text" is a comment; "#123 | ..." is a Redmine issue number.
        if trimmed.is_empty() || trimmed == "#" || trimmed.starts_with("# ") {
            continue;
        }

        let mut line = ParsedWorklogLine {
            line_number: idx + 1,
            raw: raw_line.to_string(),
            day: None,
            entry_date: None,
            jira_reference: None,
            description: None,
            hours: None,
            parse_ok: true,
            error: None,
        };

        if let Some(value) = strip_week_prefix(trimmed) {
            seen_days.clear();
            current_day = None;
            current_date = None;
            // An invalid date must not leave the previous week active, or the
            // tasks below would be booked to the wrong dates.
            week_start = parse_date(value);
            if week_start.is_none() {
                line.parse_ok = false;
                line.error = Some("Invalid WEEK date. Use WEEK: YYYY-MM-DD".into());
            }
            lines.push(line);
            continue;
        }

        if let Some(header) = parse_day_header(trimmed) {
            let resolved = match header {
                DayHeader::Weekday(day) => {
                    current_day = Some(day);
                    if !seen_days.insert(day) {
                        Err(format!(
                            "{trimmed} appears twice in one week. Add a WEEK: line before each week"
                        ))
                    } else {
                        week_start
                            .map(|start| date_in_week(start, day))
                            .ok_or_else(|| "No valid WEEK: line before this day".to_string())
                    }
                }
                DayHeader::Date(date, named) => {
                    current_day = Some(date.weekday());
                    match named {
                        Some(day) if day != date.weekday() => Err(format!(
                            "{} is a {}, not the weekday written here",
                            iso(date),
                            date.format("%A")
                        )),
                        _ => Ok(date),
                    }
                }
            };
            line.day = current_day.map(|d| format!("{d:?}"));
            current_date = resolved.as_ref().ok().copied();
            line.entry_date = current_date.map(iso);
            line.parse_ok = resolved.is_ok();
            line.error = resolved.err();
            lines.push(line);
            continue;
        }

        let task = trimmed.trim_start_matches('-').trim();
        if task.is_empty() {
            continue;
        }
        let parts: Vec<&str> = task.split('|').map(str::trim).collect();
        line.jira_reference = extract_jira_reference(parts[0]);
        line.day = current_day.map(|d| format!("{d:?}"));
        line.entry_date = current_date.map(iso);

        let (body, hours_text) = match parts.split_last() {
            Some((last, rest)) if !rest.is_empty() => (rest, Some(*last)),
            _ => (parts.as_slice(), None),
        };
        line.hours = hours_text.and_then(valid_hours);
        // Text that is not a duration belongs to the description.
        let body = match hours_text {
            Some(text) if parse_hours(text).is_none() => parts.as_slice(),
            _ => body,
        };
        line.description = Some(describe(body, line.jira_reference.as_deref()));
        line.error = if line.entry_date.is_none() {
            Some("No valid day header before this task".into())
        } else {
            hours_error(line.hours, hours_text)
        };
        line.parse_ok = line.error.is_none();
        lines.push(line);
    }

    parsed_result(week_start.map(iso), lines)
}

fn strip_week_prefix(line: &str) -> Option<&str> {
    let prefix = line.get(..5)?;
    prefix
        .eq_ignore_ascii_case("week:")
        .then(|| line[5..].trim())
}

/// Accepts `MONDAY`, `2026-12-21`, `Monday 2026-12-21`, `Mon, 21 Dec 2026`.
fn parse_day_header(line: &str) -> Option<DayHeader> {
    if line.starts_with('-') || line.contains('|') {
        return None;
    }
    let mut weekday = None;
    let mut rest = Vec::new();
    for token in line.trim_end_matches(':').split_whitespace() {
        let word = token.trim_matches(|c: char| !c.is_alphanumeric());
        if word.is_empty() {
            continue;
        }
        match parse_weekday(word) {
            Some(day) if weekday.is_none() => weekday = Some(day),
            _ => rest.push(token),
        }
    }
    if rest.is_empty() {
        return weekday.map(DayHeader::Weekday);
    }
    parse_date(&rest.join(" ")).map(|date| DayHeader::Date(date, weekday))
}

fn parse_weekday(word: &str) -> Option<Weekday> {
    match word.to_uppercase().as_str() {
        "MONDAY" | "MON" => Some(Weekday::Mon),
        "TUESDAY" | "TUE" => Some(Weekday::Tue),
        "WEDNESDAY" | "WED" => Some(Weekday::Wed),
        "THURSDAY" | "THU" => Some(Weekday::Thu),
        "FRIDAY" | "FRI" => Some(Weekday::Fri),
        "SATURDAY" | "SAT" => Some(Weekday::Sat),
        "SUNDAY" | "SUN" => Some(Weekday::Sun),
        _ => None,
    }
}

/// Only unambiguous formats: 01/02/2026 could be January or February.
fn parse_date(text: &str) -> Option<NaiveDate> {
    const FORMATS: &[&str] = &[
        "%Y-%m-%d",
        "%Y/%m/%d",
        "%d %B %Y",
        "%d-%B-%Y",
        "%B %d, %Y",
        "%B %d %Y",
    ];
    let text = text.trim();
    // Drop the time from 2026-12-21T00:00:00.
    let text = match text.get(10..11) {
        Some("T") => &text[..10],
        _ => text,
    };
    FORMATS
        .iter()
        .find_map(|format| NaiveDate::parse_from_str(text, format).ok())
        .filter(|date| (2000..2100).contains(&date.year()))
}

/// The date of `day` in the seven days beginning at `start`.
fn date_in_week(start: NaiveDate, day: Weekday) -> NaiveDate {
    let offset = (7 + day.num_days_from_sunday() - start.weekday().num_days_from_sunday()) % 7;
    start + Duration::days(offset.into())
}

fn iso(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

fn valid_hours(text: &str) -> Option<f64> {
    parse_hours(text).filter(|hours| *hours > 0.0 && *hours <= 24.0)
}

fn hours_error(hours: Option<f64>, text: Option<&str>) -> Option<String> {
    if hours.is_some() {
        return None;
    }
    Some(match text {
        Some(t) if parse_hours(t).is_some() => "Hours must be more than 0 and at most 24".into(),
        _ => "Missing or invalid hours".into(),
    })
}

/// Joins the text parts, dropping the first one when it is only the reference.
fn describe(parts: &[&str], reference: Option<&str>) -> String {
    let only_reference = reference.is_some_and(|r| parts[0].eq_ignore_ascii_case(r));
    let skip = usize::from(only_reference && parts.len() > 1);
    parts[skip..].join(" | ")
}

fn parsed_result(week_start: Option<String>, lines: Vec<ParsedWorklogLine>) -> WorklogImportResult {
    WorklogImportResult {
        week_start,
        lines,
        created_entry_ids: vec![],
        updated_entry_ids: vec![],
        matched_issues: 0,
        skipped_duplicates: 0,
        unresolved_count: 0,
        outside_week: 0,
    }
}

struct TableColumns {
    date: usize,
    hours: usize,
    description: Option<usize>,
    reference: Option<usize>,
}

fn find_columns(headers: &[String]) -> Result<TableColumns, String> {
    let find = |names: &[&str]| {
        headers
            .iter()
            .position(|h| names.contains(&h.trim().to_lowercase().as_str()))
    };
    match (find(DATE_COLUMNS), find(HOURS_COLUMNS)) {
        (Some(date), Some(hours)) => Ok(TableColumns {
            date,
            hours,
            description: find(DESCRIPTION_COLUMNS),
            reference: find(REFERENCE_COLUMNS),
        }),
        _ => Err(format!(
            "The first row must have \"date\" and \"hours\" columns. Found: {}",
            headers.join(", ")
        )),
    }
}

fn table_line(
    line_number: usize,
    raw: String,
    date: Option<NaiveDate>,
    hours_text: Option<String>,
    description: Option<String>,
    reference: Option<String>,
) -> ParsedWorklogLine {
    let hours = hours_text.as_deref().and_then(valid_hours);
    let error = if date.is_none() {
        Some("Missing or unrecognised date. Use YYYY-MM-DD".into())
    } else {
        hours_error(hours, hours_text.as_deref())
    };
    ParsedWorklogLine {
        line_number,
        raw,
        day: None,
        entry_date: date.map(iso),
        jira_reference: reference
            .map(|r| extract_jira_reference(&r).unwrap_or(r))
            .or_else(|| description.as_deref().and_then(extract_jira_reference)),
        description,
        hours,
        parse_ok: error.is_none(),
        error,
    }
}

pub fn parse_csv(content: &str) -> Result<WorklogImportResult, String> {
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(content.as_bytes());
    let headers: Vec<String> = reader
        .headers()
        .map_err(|e| e.to_string())?
        .iter()
        .map(str::to_string)
        .collect();
    let columns = find_columns(&headers)?;

    let mut lines = Vec::new();
    for (i, result) in reader.records().enumerate() {
        let record = result.map_err(|e| e.to_string())?;
        if record.iter().all(str::is_empty) {
            continue;
        }
        let get = |idx: usize| {
            record
                .get(idx)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let line_number = record.position().map_or(i + 2, |p| p.line() as usize);
        lines.push(table_line(
            line_number,
            record.iter().collect::<Vec<_>>().join(","),
            get(columns.date).as_deref().and_then(parse_date),
            get(columns.hours),
            columns.description.and_then(get),
            columns.reference.and_then(get),
        ));
    }
    Ok(parsed_result(
        lines.iter().find_map(|l| l.entry_date.clone()),
        lines,
    ))
}

pub fn parse_xlsx(bytes: &[u8]) -> Result<WorklogImportResult, String> {
    use calamine::{Reader, Xlsx};
    let mut workbook = Xlsx::new(std::io::Cursor::new(bytes))
        .map_err(|e| format!("Could not read the Excel file: {e}"))?;
    let name = workbook
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(|| "Workbook has no sheets".to_string())?;
    let range = workbook.worksheet_range(&name).map_err(|e| e.to_string())?;
    let first_row = range.start().map_or(0, |(row, _)| row as usize);

    let mut rows = range.rows();
    let headers: Vec<String> = rows
        .next()
        .ok_or_else(|| "The first sheet is empty".to_string())?
        .iter()
        .map(|c| c.to_string())
        .collect();
    let columns = find_columns(&headers)?;

    let mut lines = Vec::new();
    for (i, row) in rows.enumerate() {
        let text = |idx: usize| {
            row.get(idx)
                .map(|c| c.to_string().trim().to_string())
                .filter(|s| !s.is_empty())
        };
        if (0..row.len()).all(|idx| text(idx).is_none()) {
            continue;
        }
        let date = row.get(columns.date).and_then(cell_date);
        let hours = match row.get(columns.hours) {
            // Time cells hold a fraction of a day.
            Some(Data::DateTime(value)) => Some(format!("{:.2}", value.as_f64() * 24.0)),
            _ => text(columns.hours),
        };
        let raw = (0..row.len())
            .map(|idx| match date {
                Some(date) if idx == columns.date => iso(date),
                _ => text(idx).unwrap_or_default(),
            })
            .collect::<Vec<_>>()
            .join(",");
        lines.push(table_line(
            first_row + i + 2,
            raw,
            date,
            hours,
            columns.description.and_then(text),
            columns.reference.and_then(text),
        ));
    }
    Ok(parsed_result(
        lines.iter().find_map(|l| l.entry_date.clone()),
        lines,
    ))
}

/// Excel stores dates as a day count from 1899-12-30.
fn cell_date(cell: &Data) -> Option<NaiveDate> {
    let serial = match cell {
        Data::DateTime(value) => value.as_f64(),
        Data::Float(value) => *value,
        Data::Int(value) => *value as f64,
        other => return parse_date(&other.to_string()),
    };
    if !(36526.0..73051.0).contains(&serial) {
        return None;
    }
    NaiveDate::from_ymd_opt(1899, 12, 30).map(|epoch| epoch + Duration::days(serial as i64))
}

fn is_task(line: &ParsedWorklogLine) -> bool {
    line.description.is_some() || line.jira_reference.is_some() || line.hours.is_some()
}

fn is_in_week(line: &ParsedWorklogLine, timesheet: &WeeklyTimesheet) -> bool {
    line.entry_date
        .as_deref()
        .is_some_and(|d| d >= timesheet.week_start.as_str() && d <= timesheet.week_end.as_str())
}

/// Sort parsed lines into this week, other weeks, and lines that need fixing.
pub fn build_preview(timesheet: &WeeklyTimesheet, parsed: WorklogImportResult) -> WorklogPreview {
    let mut this_week = Vec::new();
    let mut problems = Vec::new();
    let mut other_weeks: BTreeMap<String, usize> = BTreeMap::new();
    for line in parsed.lines {
        if !is_task(&line) {
            if !line.parse_ok {
                problems.push(line);
            }
            continue;
        }
        let date = line
            .entry_date
            .as_deref()
            .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
        match date {
            None => problems.push(line),
            Some(_) if is_in_week(&line, timesheet) => this_week.push(line),
            Some(date) => {
                *other_weeks
                    .entry(iso(week_bounds_for(date).start))
                    .or_default() += 1
            }
        }
    }
    WorklogPreview {
        this_week,
        problems,
        other_weeks: other_weeks
            .into_iter()
            .map(|(week_start, count)| WorklogWeekCount { week_start, count })
            .collect(),
    }
}

/// Create draft entries for the lines dated inside the timesheet's week.
/// Lines without a JIRA id update matching recurring entries instead of duplicating them.
/// Lines for other weeks are counted; undated lines stay in the result as errors.
pub fn import_parsed(
    db: &Database,
    timesheet_id: i64,
    parsed: &WorklogImportResult,
) -> Result<WorklogImportResult, String> {
    import_parsed_with_defaults(db, timesheet_id, parsed, None)
}

pub fn import_parsed_with_defaults(
    db: &Database,
    timesheet_id: i64,
    parsed: &WorklogImportResult,
    defaults: Option<&AppSettings>,
) -> Result<WorklogImportResult, String> {
    let timesheet = db.get_timesheet(timesheet_id)?;
    let (in_week, elsewhere): (Vec<_>, Vec<_>) = parsed
        .lines
        .iter()
        .filter(|l| is_task(l))
        .partition(|l| is_in_week(l, &timesheet));

    let mut result = WorklogImportResult {
        outside_week: elsewhere.iter().filter(|l| l.entry_date.is_some()).count(),
        created_entry_ids: vec![],
        updated_entry_ids: vec![],
        matched_issues: 0,
        skipped_duplicates: 0,
        unresolved_count: 0,
        ..parsed.clone()
    };
    if in_week.is_empty() {
        return Ok(result);
    }

    let raw_lines: Vec<&str> = in_week.iter().map(|l| l.raw.as_str()).collect();
    let source_id = db.insert_source_record(&SourceRecord {
        id: 0,
        timesheet_id,
        source_type: "worklog".into(),
        external_reference: Some(timesheet.week_start.clone()),
        fingerprint: Some(fingerprint(&["worklog", &raw_lines.join("\n")])),
        raw_data: Some(serde_json::to_string(&raw_lines).unwrap_or_default()),
        processing_status: "imported".into(),
    })?;

    let templates = db.list_templates()?;
    let mut entries = db.list_entries(timesheet_id)?;
    let mut known: HashSet<String> = entries
        .iter()
        .filter_map(|e| e.fingerprint.clone())
        .collect();
    let mut claimed: HashSet<i64> = HashSet::new();

    for line in in_week {
        // Non-JIRA lines usually come from recurring templates — update hours there.
        if line.jira_reference.is_none() {
            if let Some(hours) = line.hours {
                if let Some((matched_id, suggested)) =
                    find_recurring_match(&entries, &templates, line, &claimed)
                        .map(|e| (e.id, e.status == "suggested"))
                {
                    claimed.insert(matched_id);
                    // Logging a suggested task accepts it, which adds a draft.
                    let entry_id = if suggested {
                        let accepted = crate::timesheet::accept_suggestion(db, matched_id)?;
                        let id = accepted.id;
                        claimed.insert(id);
                        entries.push(accepted);
                        id
                    } else {
                        matched_id
                    };
                    let entry = entries.iter().find(|e| e.id == entry_id).unwrap();
                    if entry.hours == Some(hours) {
                        if suggested {
                            result.updated_entry_ids.push(entry_id);
                        } else {
                            result.skipped_duplicates += 1;
                        }
                    } else {
                        db.update_entry(
                            entry_id,
                            &EntryUpdate {
                                entry_date: None,
                                project_id: None,
                                project_name: None,
                                redmine_issue_id: None,
                                issue_subject: None,
                                jira_reference: None,
                                activity_id: None,
                                activity_name: None,
                                hours: Some(hours),
                                clear_hours: false,
                                clear_issue: false,
                                description: None,
                                proposed_issue_subject: None,
                            },
                        )?;
                        result.updated_entry_ids.push(entry_id);
                        if let Some(e) = entries.iter_mut().find(|e| e.id == entry_id) {
                            e.hours = Some(hours);
                            if e.status == "approved" {
                                e.status = "draft".into();
                            }
                        }
                    }
                    let _ = db.link_entry_source(entry_id, source_id);
                    continue;
                }
            }
        }

        let entry_date = line.entry_date.clone().unwrap_or_default();
        let fp = fingerprint(&[
            "worklog",
            &entry_date,
            line.jira_reference.as_deref().unwrap_or(""),
            line.description.as_deref().unwrap_or(""),
            &line.hours.map(|h| h.to_string()).unwrap_or_default(),
        ]);
        if !known.insert(fp.clone()) {
            result.skipped_duplicates += 1;
            continue;
        }
        if !line.parse_ok {
            result.unresolved_count += 1;
        }
        let id = db.insert_entry(&TimesheetEntry {
            id: 0,
            timesheet_id,
            entry_date,
            project_id: defaults.and_then(|d| d.default_project_id),
            project_name: defaults.and_then(|d| d.default_project_name.clone()),
            redmine_issue_id: None,
            issue_subject: None,
            jira_reference: line.jira_reference.clone(),
            activity_id: defaults.and_then(|d| d.default_activity_id),
            activity_name: defaults.and_then(|d| d.default_activity_name.clone()),
            hours: line.hours,
            description: line.description.clone(),
            source_type: "worklog".into(),
            status: "draft".into(),
            redmine_time_entry_id: None,
            redmine_updated_on: None,
            error_message: line.error.clone(),
            fingerprint: Some(fp),
            proposed_issue_subject: None,
        })?;
        let _ = db.link_entry_source(id, source_id);
        result.created_entry_ids.push(id);
        if let Ok(created) = db.get_entry(id) {
            entries.push(created);
        }
    }
    Ok(result)
}

fn normalize_label(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn labels_match(a: &str, b: &str) -> bool {
    let a = normalize_label(a);
    let b = normalize_label(b);
    !a.is_empty() && !b.is_empty() && (a == b || a.contains(&b) || b.contains(&a))
}

fn entry_matches_template(entry: &TimesheetEntry, template: &ActivityTemplate) -> bool {
    if template.redmine_issue_id.is_some() {
        return entry.redmine_issue_id == template.redmine_issue_id;
    }
    if template.project_id.is_some() && entry.project_id != template.project_id {
        return false;
    }
    if template.activity_id.is_some() && entry.activity_id != template.activity_id {
        return false;
    }
    match (
        entry.description.as_deref(),
        template.default_description.as_deref(),
    ) {
        (Some(a), Some(b)) if labels_match(a, b) => true,
        (Some(a), _) if labels_match(a, &template.name) => true,
        _ => template.default_description.is_none(),
    }
}

/// Find a recurring entry for this day that matches the work-log label.
fn find_recurring_match<'a>(
    entries: &'a [TimesheetEntry],
    templates: &[ActivityTemplate],
    line: &ParsedWorklogLine,
    claimed: &HashSet<i64>,
) -> Option<&'a TimesheetEntry> {
    let needle = line.description.as_deref()?.trim();
    if needle.is_empty() {
        return None;
    }
    let date = line.entry_date.as_deref()?;
    // An accepted suggestion is represented by its draft.
    let accepted = |e: &TimesheetEntry| {
        let fp = crate::timesheet::accepted_fingerprint(e.id);
        entries
            .iter()
            .any(|other| other.fingerprint.as_deref() == Some(fp.as_str()))
    };
    let candidates: Vec<_> = entries
        .iter()
        .filter(|e| {
            e.entry_date == date
                && e.source_type == "recurring"
                && !claimed.contains(&e.id)
                && !(e.status == "suggested" && accepted(e))
        })
        .collect();
    if candidates.is_empty() {
        return None;
    }

    // Prefer an exact / close match on the entry text itself.
    if let Some(entry) = candidates.iter().find(|e| {
        e.description
            .as_deref()
            .is_some_and(|d| labels_match(d, needle))
            || e.issue_subject
                .as_deref()
                .is_some_and(|s| labels_match(s, needle))
    }) {
        return Some(*entry);
    }

    // Then match the work-log label to a template name / description.
    for template in templates {
        let name_hit = labels_match(&template.name, needle);
        let desc_hit = template
            .default_description
            .as_deref()
            .is_some_and(|d| labels_match(d, needle));
        if !name_hit && !desc_hit {
            continue;
        }
        if let Some(entry) = candidates
            .iter()
            .find(|e| entry_matches_template(e, template))
        {
            return Some(*entry);
        }
    }
    None
}

/// A blank work log covering every week that touches `date`'s month.
pub fn month_template(date: NaiveDate) -> String {
    let first = date.with_day(1).unwrap_or(date);
    let mut text = format!(
        "# WorkLedger work log for {}\n\
         #\n\
         # Lines starting with \"# \" are ignored.\n\
         # Write one task per line under its day:\n\
         #   - JIRA-123 | What you did | 2h\n\
         #   - What you did | 1h30\n\
         # Hours can be 2, 1.5, 2h30, 45m or 2:30.\n\
         # Keep the WEEK: line above each week. It sets the dates for the days below it.\n",
        first.format("%B %Y")
    );
    let mut week = week_bounds_for(first).start;
    while week <= first || week.month() == first.month() {
        text.push_str(&format!("\nWEEK: {}\n", iso(week)));
        for i in 0..7 {
            let day = (week + Duration::days(i)).format("%A").to_string();
            text.push_str(&format!("\n{}\n", day.to_uppercase()));
        }
        week += Duration::days(7);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tasks(parsed: &WorklogImportResult) -> Vec<&ParsedWorklogLine> {
        parsed.lines.iter().filter(|l| is_task(l)).collect()
    }

    fn sheet(start: &str, end: &str) -> WeeklyTimesheet {
        WeeklyTimesheet {
            id: 1,
            week_start: start.into(),
            week_end: end.into(),
            status: "draft".into(),
            connection_id: None,
        }
    }

    const MONTH: &str = "\
WEEK: 2026-12-13
MONDAY
- PROJ-0021 | Earlier week | 3h

WEEK: 2026-12-20
SUNDAY
- Release support | 1h
MONDAY
- PROJ-0021 | Authentication improvements | 2h
- PR review | 1h
TUESDAY
- PROJ-0021 | Forgot the hours
";

    #[test]
    fn parses_sample_txt() {
        let parsed = parse_txt(MONTH, None);
        let tasks = tasks(&parsed);
        assert_eq!(tasks.len(), 5);
        assert_eq!(tasks[0].entry_date.as_deref(), Some("2026-12-14"));
        assert_eq!(tasks[1].entry_date.as_deref(), Some("2026-12-20"));
        assert_eq!(tasks[2].jira_reference.as_deref(), Some("PROJ-0021"));
        assert_eq!(
            tasks[2].description.as_deref(),
            Some("Authentication improvements")
        );
        assert_eq!(tasks[2].hours, Some(2.0));
        assert_eq!(tasks[2].entry_date.as_deref(), Some("2026-12-21"));
    }

    #[test]
    fn preview_picks_only_the_open_week_from_a_month_file() {
        let preview = build_preview(&sheet("2026-12-20", "2026-12-26"), parse_txt(MONTH, None));
        assert_eq!(preview.this_week.len(), 4);
        assert_eq!(preview.this_week.iter().filter(|l| !l.parse_ok).count(), 1);
        assert_eq!(preview.other_weeks.len(), 1);
        assert_eq!(preview.other_weeks[0].count, 1);
        assert!(preview.problems.is_empty());
    }

    #[test]
    fn import_creates_only_open_week_entries_and_skips_repeats() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(dir.path()).unwrap();
        let week = db
            .create_timesheet("2026-12-20", "2026-12-26", None)
            .unwrap();
        let parsed = parse_txt(MONTH, None);
        let first = import_parsed(&db, week.id, &parsed).unwrap();
        assert_eq!(first.created_entry_ids.len(), 4);
        assert_eq!(first.outside_week, 1);
        assert_eq!(first.unresolved_count, 1);
        let again = import_parsed(&db, week.id, &parsed).unwrap();
        assert!(again.created_entry_ids.is_empty());
        assert_eq!(again.skipped_duplicates, 4);
    }

    #[test]
    fn never_silently_drops_bad_lines() {
        let sample = "WEEK: 2026-12-21\nMONDAY\n- totally broken line without hours\n";
        let parsed = parse_txt(sample, None);
        assert!(parsed.lines.iter().any(|l| !l.parse_ok));
    }

    #[test]
    fn invalid_week_does_not_reuse_the_previous_week() {
        let parsed = parse_txt(
            "WEEK: 2026-12-20\nMONDAY\n- A | 1h\nWEEK: 2026-13-40\nMONDAY\n- B | 1h\n",
            None,
        );
        let tasks = tasks(&parsed);
        assert_eq!(tasks[1].entry_date, None);
        assert!(!tasks[1].parse_ok);
    }

    #[test]
    fn repeated_weekday_without_week_line_is_an_error() {
        let start = NaiveDate::from_ymd_opt(2026, 12, 20);
        let parsed = parse_txt("MONDAY\n- A | 1h\nMONDAY\n- B | 1h\n", start);
        let tasks = tasks(&parsed);
        assert!(tasks[0].parse_ok);
        assert!(!tasks[1].parse_ok);
    }

    #[test]
    fn accepts_dated_day_headers() {
        for header in [
            "2026-12-21",
            "Monday 2026-12-21",
            "Mon, 21 Dec 2026:",
            "December 21, 2026",
        ] {
            let parsed = parse_txt(&format!("{header}\n- A | 1h\n"), None);
            assert_eq!(
                tasks(&parsed)[0].entry_date.as_deref(),
                Some("2026-12-21"),
                "{header}"
            );
        }
        let wrong = parse_txt("Friday 2026-12-21\n- A | 1h\n", None);
        assert!(!wrong.lines[0].parse_ok);
    }

    #[test]
    fn rejects_impossible_hours_but_keeps_the_text() {
        let parsed = parse_txt("2026-12-21\n- PR review | 30h\n", None);
        let task = tasks(&parsed)[0];
        assert_eq!(task.hours, None);
        assert_eq!(task.description.as_deref(), Some("PR review"));
        assert!(!task.parse_ok);
    }

    #[test]
    fn keeps_first_column_when_it_is_not_a_jira_reference() {
        let parsed = parse_txt("2026-12-21\n- #2480 | Daily scrum | 30m\n", None);
        assert_eq!(
            tasks(&parsed)[0].description.as_deref(),
            Some("#2480 | Daily scrum")
        );
    }

    #[test]
    fn csv_validates_columns_and_dates() {
        assert!(parse_csv("foo,bar\n1,2\n").is_err());
        let parsed = parse_csv(
            "Date,Reference,Description,Hours\n2026-12-21,PROJ-1,Work,2h30\n21/12/2026,,Other,1\n",
        )
        .unwrap();
        assert_eq!(parsed.lines[0].hours, Some(2.5));
        assert!(parsed.lines[0].parse_ok);
        assert_eq!(parsed.lines[1].entry_date, None);
        assert!(!parsed.lines[1].parse_ok);
    }

    #[test]
    fn excel_serial_dates_become_calendar_dates() {
        assert_eq!(
            cell_date(&Data::Float(46377.0)),
            NaiveDate::from_ymd_opt(2026, 12, 21)
        );
    }

    #[test]
    fn decodes_notepad_encodings_and_rejects_other_files() {
        assert_eq!(decode_text(b"\xEF\xBB\xBFWEEK:").unwrap(), "WEEK:");
        assert_eq!(decode_text(b"\xFF\xFEW\0E\0").unwrap(), "WE");
        assert!(parse_file("notes.docx", b"x", None).is_err());
        assert!(parse_file("empty.txt", b"", None).is_err());
    }

    #[test]
    fn template_covers_the_month_and_imports_nothing_until_filled() {
        let text = month_template(NaiveDate::from_ymd_opt(2026, 12, 30).unwrap());
        assert_eq!(text.matches("\nWEEK: ").count(), 5);
        let parsed = parse_txt(&text, None);
        assert!(parsed.lines.iter().all(|l| l.parse_ok));
        assert!(tasks(&parsed).is_empty());

        let filled = text.replacen("\nMONDAY\n", "\nMONDAY\n- PROJ-1 | Work | 2h\n", 1);
        assert_eq!(
            tasks(&parse_txt(&filled, None))[0].entry_date.as_deref(),
            Some("2026-11-30")
        );
    }

    #[test]
    fn import_updates_recurring_hours_for_non_jira_lines() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(dir.path()).unwrap();
        let week = db
            .create_timesheet("2026-12-20", "2026-12-26", None)
            .unwrap();
        db.save_template(&ActivityTemplate {
            id: 0,
            name: "Daily Scrum".into(),
            default_hours: Some(0.25),
            default_description: Some("Daily Stand up".into()),
            generation_mode: "default".into(),
            applicable_days: vec!["mon".into()],
            project_id: Some(1),
            project_name: Some("Conarc".into()),
            redmine_issue_id: Some(2480),
            issue_subject: Some("Daily Scrum".into()),
            activity_id: Some(5),
            activity_name: Some("Meeting".into()),
            is_active: true,
        })
        .unwrap();
        db.save_template(&ActivityTemplate {
            id: 0,
            name: "PR Review".into(),
            default_hours: Some(0.5),
            default_description: None,
            generation_mode: "default".into(),
            applicable_days: vec!["mon".into()],
            project_id: Some(1),
            project_name: Some("Conarc".into()),
            redmine_issue_id: Some(14306),
            issue_subject: Some("Task 54450: PR Review".into()),
            activity_id: Some(8),
            activity_name: Some("Review".into()),
            is_active: true,
        })
        .unwrap();
        crate::sources::recurring::generate_for_week(&db, week.id, None).unwrap();
        let before = db.list_entries(week.id).unwrap();
        assert_eq!(before.len(), 2);

        let parsed = parse_txt(
            "WEEK: 2026-12-20\nMONDAY\n- Daily Scrum | 0.5\n- PR Review | 1\n- IFMNEW-454 | Add New Feature | 4\n",
            None,
        );
        let result = import_parsed(&db, week.id, &parsed).unwrap();
        assert_eq!(result.updated_entry_ids.len(), 2);
        assert_eq!(result.created_entry_ids.len(), 1);
        let entries = db.list_entries(week.id).unwrap();
        assert_eq!(entries.len(), 3);
        let scrum = entries
            .iter()
            .find(|e| e.redmine_issue_id == Some(2480))
            .unwrap();
        assert_eq!(scrum.hours, Some(0.5));
        assert_eq!(scrum.source_type, "recurring");
        let review = entries
            .iter()
            .find(|e| e.redmine_issue_id == Some(14306))
            .unwrap();
        assert_eq!(review.hours, Some(1.0));
        let feature = entries
            .iter()
            .find(|e| e.jira_reference.as_deref() == Some("IFMNEW-454"))
            .unwrap();
        assert_eq!(feature.hours, Some(4.0));
        assert_eq!(feature.description.as_deref(), Some("Add New Feature"));
    }

    #[test]
    fn importing_a_suggested_task_accepts_it_once() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(dir.path()).unwrap();
        let week = db
            .create_timesheet("2026-12-20", "2026-12-26", None)
            .unwrap();
        db.save_template(&ActivityTemplate {
            id: 0,
            name: "Daily Scrum".into(),
            default_hours: Some(0.25),
            default_description: None,
            generation_mode: "suggestion".into(),
            applicable_days: vec!["mon".into(), "tue".into()],
            project_id: Some(1),
            project_name: Some("Conarc".into()),
            redmine_issue_id: Some(2480),
            issue_subject: Some("Daily Scrum".into()),
            activity_id: Some(5),
            activity_name: Some("Meeting".into()),
            is_active: true,
        })
        .unwrap();
        crate::sources::recurring::generate_for_week(&db, week.id, None).unwrap();

        for hours in ["0.5", "1"] {
            let text = format!("WEEK: 2026-12-20\nMONDAY\n- Daily Scrum | {hours}\n");
            let result = import_parsed(&db, week.id, &parse_txt(&text, None)).unwrap();
            assert_eq!(result.updated_entry_ids.len(), 1);
            assert!(result.created_entry_ids.is_empty());
        }
        let entries = db.list_entries(week.id).unwrap();
        let drafts: Vec<_> = entries.iter().filter(|e| e.status == "draft").collect();
        assert_eq!(drafts.len(), 1);
        assert_eq!(drafts[0].hours, Some(1.0));
        let suggested = entries.iter().filter(|e| e.status == "suggested").count();
        assert_eq!(suggested, 2);
    }

    #[test]
    fn labels_match_ignores_case_and_punctuation() {
        assert!(labels_match("Daily Scrum", "daily scrum"));
        assert!(labels_match("PR Review", "PR review"));
        assert!(labels_match("PR Review", "Task 54450: PR Review"));
        assert!(!labels_match("Daily Scrum", "Billing bug"));
    }
}
