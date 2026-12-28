mod schema;

use crate::models::*;
use chrono::Datelike;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Database {
    conn: Mutex<Connection>,
    path: PathBuf,
}

impl Database {
    pub fn open(app_data_dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(app_data_dir)
            .map_err(|e| format!("Failed to create app data dir: {e}"))?;
        let path = app_data_dir.join("workledger.db");
        let conn = Connection::open(&path).map_err(|e| format!("Failed to open database: {e}"))?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")
            .map_err(|e| format!("Failed to configure database: {e}"))?;
        schema::migrate(&conn)?;
        if schema::needs_sunday_weeks(&conn)? {
            Self::back_up(
                &conn,
                &app_data_dir.join("workledger.before-sunday-weeks.db"),
            )?;
            schema::shift_weeks_to_sunday(&conn)?;
        }
        Self::recover_interrupted_submits(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            path,
        })
    }

    /// Nothing is being submitted while the app starts, so entries still marked
    /// that way were interrupted. Id 0 was stored when Redmine returned no id.
    fn recover_interrupted_submits(conn: &Connection) -> Result<(), String> {
        conn.execute(
            "UPDATE timesheet_entries
             SET status = 'unknown',
                 redmine_time_entry_id = NULLIF(redmine_time_entry_id, 0),
                 error_message = 'The last submit was interrupted. Approve and submit again; Redmine is checked first.'
             WHERE status = 'submitting' OR redmine_time_entry_id = 0",
            [],
        )
        .map(|_| ())
        .map_err(|e| format!("Recovering interrupted submits failed: {e}"))
    }

    /// Copy the database unless it is empty or the backup already exists.
    fn back_up(conn: &Connection, target: &Path) -> Result<(), String> {
        let has_weeks: bool = conn
            .query_row("SELECT EXISTS (SELECT 1 FROM weekly_timesheets)", [], |r| {
                r.get(0)
            })
            .map_err(|e| e.to_string())?;
        if !has_weeks || target.exists() {
            return Ok(());
        }
        conn.execute("VACUUM INTO ?1", params![target.to_string_lossy()])
            .map(|_| ())
            .map_err(|e| format!("Database backup failed: {e}"))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn with_conn<T>(
        &self,
        f: impl FnOnce(&Connection) -> Result<T, String>,
    ) -> Result<T, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        f(&conn)
    }

    pub fn ensure_default_connection(&self, name: &str, base_url: &str) -> Result<i64, String> {
        self.with_conn(|conn| {
            let existing: Option<i64> = conn
                .query_row(
                    "SELECT id FROM connections WHERE is_default = 1 LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some(id) = existing {
                conn.execute(
                    "UPDATE connections SET name = ?1, base_url = ?2 WHERE id = ?3",
                    params![name, base_url, id],
                )
                .map_err(|e| e.to_string())?;
                return Ok(id);
            }
            conn.execute(
                "INSERT INTO connections (name, base_url, comment_max_length, is_default)
                 VALUES (?1, ?2, 255, 1)",
                params![name, base_url],
            )
            .map_err(|e| e.to_string())?;
            Ok(conn.last_insert_rowid())
        })
    }

    pub fn get_default_connection(&self) -> Result<Option<ConnectionSettings>, String> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, name, base_url, comment_max_length, is_default
                 FROM connections WHERE is_default = 1 LIMIT 1",
                [],
                |r| {
                    Ok(ConnectionSettings {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        base_url: r.get(2)?,
                        comment_max_length: r.get(3)?,
                        is_default: r.get::<_, i64>(4)? == 1,
                    })
                },
            )
            .optional()
            .map_err(|e| e.to_string())
        })
    }

    pub fn update_connection(
        &self,
        id: i64,
        name: &str,
        base_url: &str,
        comment_max_length: i32,
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE connections SET name = ?1, base_url = ?2, comment_max_length = ?3 WHERE id = ?4",
                params![name, base_url, comment_max_length, id],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn get_settings(&self) -> Result<AppSettings, String> {
        self.with_conn(|conn| {
            let row: Option<(String, Option<String>)> = conn
                .query_row(
                    "SELECT key, value FROM settings WHERE key = 'app'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some((_, Some(value))) = row {
                serde_json::from_str(&value).map_err(|e| e.to_string())
            } else {
                Ok(AppSettings::default())
            }
        })
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), String> {
        let value = serde_json::to_string(settings).map_err(|e| e.to_string())?;
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO settings (key, value) VALUES ('app', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![value],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn create_timesheet(
        &self,
        week_start: &str,
        week_end: &str,
        connection_id: Option<i64>,
    ) -> Result<WeeklyTimesheet, String> {
        self.with_conn(|conn| {
            if let Some(existing) = Self::find_timesheet_by_week_conn(conn, week_start)? {
                return Ok(existing);
            }
            conn.execute(
                "INSERT INTO weekly_timesheets (week_start, week_end, status, connection_id)
                 VALUES (?1, ?2, 'draft', ?3)",
                params![week_start, week_end, connection_id],
            )
            .map_err(|e| e.to_string())?;
            let id = conn.last_insert_rowid();
            let start = chrono::NaiveDate::parse_from_str(week_start, "%Y-%m-%d")
                .map_err(|e| e.to_string())?;
            for i in 0..7 {
                let day = start + chrono::Duration::days(i);
                let day_type = match day.weekday() {
                    chrono::Weekday::Sat | chrono::Weekday::Sun => "holiday",
                    _ => "working",
                };
                conn.execute(
                    "INSERT INTO timesheet_days (timesheet_id, day_date, day_type)
                     VALUES (?1, ?2, ?3)",
                    params![id, day.format("%Y-%m-%d").to_string(), day_type],
                )
                .map_err(|e| e.to_string())?;
            }
            Self::get_timesheet_conn(conn, id)
        })
    }

    pub fn get_timesheet(&self, id: i64) -> Result<WeeklyTimesheet, String> {
        self.with_conn(|conn| Self::get_timesheet_conn(conn, id))
    }

    pub fn list_timesheets(&self) -> Result<Vec<WeeklyTimesheet>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, week_start, week_end, status, connection_id
                     FROM weekly_timesheets ORDER BY week_start DESC",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(WeeklyTimesheet {
                        id: r.get(0)?,
                        week_start: r.get(1)?,
                        week_end: r.get(2)?,
                        status: r.get(3)?,
                        connection_id: r.get(4)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())
        })
    }

    fn find_timesheet_by_week_conn(
        conn: &Connection,
        week_start: &str,
    ) -> Result<Option<WeeklyTimesheet>, String> {
        conn.query_row(
            "SELECT id, week_start, week_end, status, connection_id
             FROM weekly_timesheets WHERE week_start = ?1",
            params![week_start],
            |r| {
                Ok(WeeklyTimesheet {
                    id: r.get(0)?,
                    week_start: r.get(1)?,
                    week_end: r.get(2)?,
                    status: r.get(3)?,
                    connection_id: r.get(4)?,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    fn get_timesheet_conn(conn: &Connection, id: i64) -> Result<WeeklyTimesheet, String> {
        conn.query_row(
            "SELECT id, week_start, week_end, status, connection_id
             FROM weekly_timesheets WHERE id = ?1",
            params![id],
            |r| {
                Ok(WeeklyTimesheet {
                    id: r.get(0)?,
                    week_start: r.get(1)?,
                    week_end: r.get(2)?,
                    status: r.get(3)?,
                    connection_id: r.get(4)?,
                })
            },
        )
        .map_err(|e| format!("Timesheet not found: {e}"))
    }

    pub fn get_days(&self, timesheet_id: i64) -> Result<Vec<TimesheetDay>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, timesheet_id, day_date, day_type, note
                     FROM timesheet_days WHERE timesheet_id = ?1 ORDER BY day_date",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![timesheet_id], |r| {
                    Ok(TimesheetDay {
                        id: r.get(0)?,
                        timesheet_id: r.get(1)?,
                        day_date: r.get(2)?,
                        day_type: r.get(3)?,
                        note: r.get(4)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())
        })
    }

    pub fn set_day_type(
        &self,
        timesheet_id: i64,
        day_date: &str,
        day_type: &str,
        note: Option<&str>,
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE timesheet_days SET day_type = ?1, note = ?2
                 WHERE timesheet_id = ?3 AND day_date = ?4",
                params![day_type, note, timesheet_id, day_date],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn list_entries(&self, timesheet_id: i64) -> Result<Vec<TimesheetEntry>, String> {
        self.with_conn(|conn| Self::list_entries_conn(conn, timesheet_id))
    }

    fn list_entries_conn(
        conn: &Connection,
        timesheet_id: i64,
    ) -> Result<Vec<TimesheetEntry>, String> {
        let mut stmt = conn
            .prepare(
                "SELECT id, timesheet_id, entry_date, project_id, project_name, redmine_issue_id,
                        issue_subject, jira_reference, activity_id, activity_name, hours,
                        description, source_type, status, redmine_time_entry_id,
                        redmine_updated_on, error_message, fingerprint, proposed_issue_subject
                 FROM timesheet_entries
                 WHERE timesheet_id = ?1
                 ORDER BY entry_date, id",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![timesheet_id], Self::map_entry)
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    fn map_entry(r: &rusqlite::Row<'_>) -> rusqlite::Result<TimesheetEntry> {
        Ok(TimesheetEntry {
            id: r.get(0)?,
            timesheet_id: r.get(1)?,
            entry_date: r.get(2)?,
            project_id: r.get(3)?,
            project_name: r.get(4)?,
            redmine_issue_id: r.get(5)?,
            issue_subject: r.get(6)?,
            jira_reference: r.get(7)?,
            activity_id: r.get(8)?,
            activity_name: r.get(9)?,
            hours: r.get(10)?,
            description: r.get(11)?,
            source_type: r.get(12)?,
            status: r.get(13)?,
            redmine_time_entry_id: r.get(14)?,
            redmine_updated_on: r.get(15)?,
            error_message: r.get(16)?,
            fingerprint: r.get(17)?,
            proposed_issue_subject: r.get(18)?,
        })
    }

    pub fn get_entry(&self, id: i64) -> Result<TimesheetEntry, String> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, timesheet_id, entry_date, project_id, project_name, redmine_issue_id,
                        issue_subject, jira_reference, activity_id, activity_name, hours,
                        description, source_type, status, redmine_time_entry_id,
                        redmine_updated_on, error_message, fingerprint, proposed_issue_subject
                 FROM timesheet_entries WHERE id = ?1",
                params![id],
                Self::map_entry,
            )
            .map_err(|e| format!("Entry not found: {e}"))
        })
    }

    pub fn insert_entry(&self, entry: &TimesheetEntry) -> Result<i64, String> {
        self.with_conn(|conn| {
            if let Some(fp) = &entry.fingerprint {
                let exists: Option<i64> = conn
                    .query_row(
                        "SELECT id FROM timesheet_entries
                         WHERE timesheet_id = ?1 AND fingerprint = ?2",
                        params![entry.timesheet_id, fp],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| e.to_string())?;
                if let Some(id) = exists {
                    return Ok(id);
                }
            }
            conn.execute(
                "INSERT INTO timesheet_entries (
                    timesheet_id, entry_date, project_id, project_name, redmine_issue_id,
                    issue_subject, jira_reference, activity_id, activity_name, hours,
                    description, source_type, status, redmine_time_entry_id,
                    redmine_updated_on, error_message, fingerprint, proposed_issue_subject
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)",
                params![
                    entry.timesheet_id,
                    entry.entry_date,
                    entry.project_id,
                    entry.project_name,
                    entry.redmine_issue_id,
                    entry.issue_subject,
                    entry.jira_reference,
                    entry.activity_id,
                    entry.activity_name,
                    entry.hours,
                    entry.description,
                    entry.source_type,
                    entry.status,
                    entry.redmine_time_entry_id,
                    entry.redmine_updated_on,
                    entry.error_message,
                    entry.fingerprint,
                    entry.proposed_issue_subject,
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(conn.last_insert_rowid())
        })
    }

    pub fn update_entry(&self, id: i64, update: &EntryUpdate) -> Result<TimesheetEntry, String> {
        self.with_conn(|conn| {
            let mut entry = conn
                .query_row(
                    "SELECT id, timesheet_id, entry_date, project_id, project_name, redmine_issue_id,
                            issue_subject, jira_reference, activity_id, activity_name, hours,
                            description, source_type, status, redmine_time_entry_id,
                            redmine_updated_on, error_message, fingerprint, proposed_issue_subject
                     FROM timesheet_entries WHERE id = ?1",
                    params![id],
                    Self::map_entry,
                )
                .map_err(|e| e.to_string())?;

            if let Some(v) = &update.entry_date {
                entry.entry_date = v.clone();
            }
            if let Some(v) = update.project_id {
                entry.project_id = Some(v);
            }
            if let Some(v) = &update.project_name {
                entry.project_name = Some(v.clone());
            }
            if update.clear_issue {
                entry.redmine_issue_id = None;
                entry.issue_subject = None;
            }
            if let Some(v) = update.redmine_issue_id {
                entry.redmine_issue_id = Some(v);
            }
            if let Some(v) = &update.issue_subject {
                entry.issue_subject = Some(v.clone());
            }
            if let Some(v) = &update.jira_reference {
                entry.jira_reference = Some(v.clone());
            }
            if let Some(v) = update.activity_id {
                entry.activity_id = Some(v);
            }
            if let Some(v) = &update.activity_name {
                entry.activity_name = Some(v.clone());
            }
            if update.clear_hours {
                entry.hours = None;
            } else if let Some(v) = update.hours {
                entry.hours = Some(v);
            }
            if let Some(v) = &update.description {
                entry.description = Some(v.clone());
            }
            if let Some(v) = &update.proposed_issue_subject {
                entry.proposed_issue_subject = Some(v.clone());
            }

            if entry.redmine_time_entry_id.is_some() && entry.status == "submitted" {
                entry.status = "modified".into();
            } else if entry.status == "approved" || entry.status == "suggested" {
                entry.status = "draft".into();
            }
            entry.error_message = None;

            conn.execute(
                "UPDATE timesheet_entries SET
                    entry_date=?1, project_id=?2, project_name=?3, redmine_issue_id=?4,
                    issue_subject=?5, jira_reference=?6, activity_id=?7, activity_name=?8,
                    hours=?9, description=?10, status=?11, error_message=NULL,
                    proposed_issue_subject=?12
                 WHERE id=?13",
                params![
                    entry.entry_date,
                    entry.project_id,
                    entry.project_name,
                    entry.redmine_issue_id,
                    entry.issue_subject,
                    entry.jira_reference,
                    entry.activity_id,
                    entry.activity_name,
                    entry.hours,
                    entry.description,
                    entry.status,
                    entry.proposed_issue_subject,
                    id,
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(entry)
        })
    }

    pub fn set_entry_status(
        &self,
        id: i64,
        status: &str,
        error: Option<&str>,
        redmine_time_entry_id: Option<i64>,
        redmine_updated_on: Option<&str>,
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE timesheet_entries SET status = ?1, error_message = ?2,
                    redmine_time_entry_id = COALESCE(?3, redmine_time_entry_id),
                    redmine_updated_on = COALESCE(?4, redmine_updated_on)
                 WHERE id = ?5",
                params![status, error, redmine_time_entry_id, redmine_updated_on, id],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn delete_entry(&self, id: i64) -> Result<(), String> {
        self.with_conn(|conn| {
            let status: String = conn
                .query_row(
                    "SELECT status FROM timesheet_entries WHERE id = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if status == "submitted" {
                return Err("Cannot delete an entry already in Redmine from WorkLedger".into());
            }
            conn.execute("DELETE FROM timesheet_entries WHERE id = ?1", params![id])
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    /// Delete drafts that were never sent to Redmine. Returns how many were removed.
    pub fn clear_drafts(&self, timesheet_id: i64, day_date: Option<&str>) -> Result<usize, String> {
        self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM timesheet_entries
                 WHERE timesheet_id = ?1 AND status = 'draft'
                   AND redmine_time_entry_id IS NULL
                   AND (?2 IS NULL OR entry_date = ?2)",
                params![timesheet_id, day_date],
            )
            .map_err(|e| e.to_string())
        })
    }

    /// Delete all unsent entries (draft, suggested, approved, failed) for a single day.
    /// Entries that may have reached Redmine are kept so they can still be resolved.
    pub fn clear_day_unsent(&self, timesheet_id: i64, day_date: &str) -> Result<usize, String> {
        self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM timesheet_entries
                 WHERE timesheet_id = ?1 AND entry_date = ?2
                   AND redmine_time_entry_id IS NULL
                   AND status NOT IN ('submitting', 'unknown')",
                params![timesheet_id, day_date],
            )
            .map_err(|e| e.to_string())
        })
    }

    pub fn upsert_redmine_entries(
        &self,
        timesheet_id: i64,
        entries: &[RedmineTimeEntry],
        issue_subjects: &HashMap<i64, String>,
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            for te in entries {
                let subject = te.issue_id.and_then(|id| issue_subjects.get(&id));
                let existing: Option<(i64, String)> = conn
                    .query_row(
                        "SELECT id, status FROM timesheet_entries
                         WHERE timesheet_id = ?1 AND redmine_time_entry_id = ?2",
                        params![timesheet_id, te.id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                    .map_err(|e| e.to_string())?;

                match existing {
                    Some((id, status)) if status == "modified" || status == "failed" => {
                        // Keep local edits; only refresh snapshot metadata.
                        conn.execute(
                            "UPDATE timesheet_entries SET redmine_updated_on = ?1,
                                issue_subject = CASE WHEN redmine_issue_id IS ?3
                                    THEN COALESCE(?4, issue_subject) ELSE issue_subject END
                             WHERE id = ?2",
                            params![te.updated_on, id, te.issue_id, subject],
                        )
                        .map_err(|e| e.to_string())?;
                    }
                    Some((id, _)) => {
                        conn.execute(
                            "UPDATE timesheet_entries SET
                                entry_date=?1, project_id=?2, project_name=?3, redmine_issue_id=?4,
                                activity_id=?5, activity_name=?6, hours=?7, description=?8,
                                status='submitted', redmine_updated_on=?9, source_type='redmine',
                                issue_subject=COALESCE(?11,
                                    CASE WHEN redmine_issue_id IS ?4 THEN issue_subject END)
                             WHERE id=?10",
                            params![
                                te.spent_on,
                                te.project_id,
                                te.project_name,
                                te.issue_id,
                                te.activity_id,
                                te.activity_name,
                                te.hours,
                                te.comments,
                                te.updated_on,
                                id,
                                subject,
                            ],
                        )
                        .map_err(|e| e.to_string())?;
                    }
                    None => {
                        conn.execute(
                            "INSERT INTO timesheet_entries (
                                timesheet_id, entry_date, project_id, project_name, redmine_issue_id,
                                activity_id, activity_name, hours, description, source_type, status,
                                redmine_time_entry_id, redmine_updated_on, issue_subject
                             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,'redmine','submitted',?10,?11,?12)",
                            params![
                                timesheet_id,
                                te.spent_on,
                                te.project_id,
                                te.project_name,
                                te.issue_id,
                                te.activity_id,
                                te.activity_name,
                                te.hours,
                                te.comments,
                                te.id,
                                te.updated_on,
                                subject,
                            ],
                        )
                        .map_err(|e| e.to_string())?;
                    }
                }
            }
            Ok(())
        })
    }

    pub fn list_templates(&self) -> Result<Vec<ActivityTemplate>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, name, default_hours, default_description, generation_mode,
                            applicable_days, project_id, project_name, redmine_issue_id,
                            issue_subject, activity_id, activity_name, is_active
                     FROM activity_templates ORDER BY name",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |r| {
                    let days_json: String = r.get(5)?;
                    let applicable_days: Vec<String> =
                        serde_json::from_str(&days_json).unwrap_or_default();
                    Ok(ActivityTemplate {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        default_hours: r.get(2)?,
                        default_description: r.get(3)?,
                        generation_mode: r.get(4)?,
                        applicable_days,
                        project_id: r.get(6)?,
                        project_name: r.get(7)?,
                        redmine_issue_id: r.get(8)?,
                        issue_subject: r.get(9)?,
                        activity_id: r.get(10)?,
                        activity_name: r.get(11)?,
                        is_active: r.get::<_, i64>(12)? == 1,
                    })
                })
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())
        })
    }

    pub fn save_template(&self, template: &ActivityTemplate) -> Result<i64, String> {
        let days = serde_json::to_string(&template.applicable_days).map_err(|e| e.to_string())?;
        self.with_conn(|conn| {
            if template.id > 0 {
                conn.execute(
                    "UPDATE activity_templates SET
                        name=?1, default_hours=?2, default_description=?3, generation_mode=?4,
                        applicable_days=?5, project_id=?6, project_name=?7, redmine_issue_id=?8,
                        issue_subject=?9, activity_id=?10, activity_name=?11, is_active=?12
                     WHERE id=?13",
                    params![
                        template.name,
                        template.default_hours,
                        template.default_description,
                        template.generation_mode,
                        days,
                        template.project_id,
                        template.project_name,
                        template.redmine_issue_id,
                        template.issue_subject,
                        template.activity_id,
                        template.activity_name,
                        if template.is_active { 1 } else { 0 },
                        template.id,
                    ],
                )
                .map_err(|e| e.to_string())?;
                Ok(template.id)
            } else {
                conn.execute(
                    "INSERT INTO activity_templates (
                        name, default_hours, default_description, generation_mode, applicable_days,
                        project_id, project_name, redmine_issue_id, issue_subject,
                        activity_id, activity_name, is_active
                     ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                    params![
                        template.name,
                        template.default_hours,
                        template.default_description,
                        template.generation_mode,
                        days,
                        template.project_id,
                        template.project_name,
                        template.redmine_issue_id,
                        template.issue_subject,
                        template.activity_id,
                        template.activity_name,
                        if template.is_active { 1 } else { 0 },
                    ],
                )
                .map_err(|e| e.to_string())?;
                Ok(conn.last_insert_rowid())
            }
        })
    }

    pub fn delete_template(&self, id: i64) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM activity_templates WHERE id = ?1", params![id])
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn record_recurring_deleted(
        &self,
        timesheet_id: i64,
        template_id: i64,
        day_date: &str,
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR IGNORE INTO recurring_occurrences
                 (timesheet_id, template_id, day_date, is_deleted)
                 VALUES (?1, ?2, ?3, 1)",
                params![timesheet_id, template_id, day_date],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn is_recurring_deleted(
        &self,
        timesheet_id: i64,
        template_id: i64,
        day_date: &str,
    ) -> Result<bool, String> {
        self.with_conn(|conn| {
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM recurring_occurrences
                     WHERE timesheet_id=?1 AND template_id=?2 AND day_date=?3 AND is_deleted=1",
                    params![timesheet_id, template_id, day_date],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            Ok(count > 0)
        })
    }

    pub fn save_week_override(&self, override_row: &WeekOverride) -> Result<i64, String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO week_overrides (timesheet_id, template_id, scope, day_date, description)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    override_row.timesheet_id,
                    override_row.template_id,
                    override_row.scope,
                    override_row.day_date,
                    override_row.description,
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(conn.last_insert_rowid())
        })
    }

    pub fn get_description_override(
        &self,
        timesheet_id: i64,
        template_id: i64,
        day_date: &str,
    ) -> Result<Option<String>, String> {
        self.with_conn(|conn| {
            let daily: Option<String> = conn
                .query_row(
                    "SELECT description FROM week_overrides
                     WHERE timesheet_id=?1 AND template_id=?2 AND scope='daily' AND day_date=?3
                     ORDER BY id DESC LIMIT 1",
                    params![timesheet_id, template_id, day_date],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if daily.is_some() {
                return Ok(daily);
            }
            let weekly: Option<String> = conn
                .query_row(
                    "SELECT description FROM week_overrides
                     WHERE timesheet_id=?1 AND template_id=?2 AND scope='weekly'
                     ORDER BY id DESC LIMIT 1",
                    params![timesheet_id, template_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            Ok(weekly)
        })
    }

    pub fn get_mapping(
        &self,
        connection_id: i64,
        jira_reference: &str,
    ) -> Result<Option<IssueMapping>, String> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, connection_id, jira_reference, redmine_issue_id,
                        redmine_project_id, issue_subject
                 FROM issue_mappings
                 WHERE connection_id = ?1 AND jira_reference = ?2",
                params![connection_id, jira_reference],
                |r| {
                    Ok(IssueMapping {
                        id: r.get(0)?,
                        connection_id: r.get(1)?,
                        jira_reference: r.get(2)?,
                        redmine_issue_id: r.get(3)?,
                        redmine_project_id: r.get(4)?,
                        issue_subject: r.get(5)?,
                    })
                },
            )
            .optional()
            .map_err(|e| e.to_string())
        })
    }

    pub fn save_mapping(&self, mapping: &IssueMapping) -> Result<i64, String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO issue_mappings
                    (connection_id, jira_reference, redmine_issue_id, redmine_project_id, issue_subject)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(connection_id, jira_reference) DO UPDATE SET
                    redmine_issue_id = excluded.redmine_issue_id,
                    redmine_project_id = excluded.redmine_project_id,
                    issue_subject = excluded.issue_subject",
                params![
                    mapping.connection_id,
                    mapping.jira_reference,
                    mapping.redmine_issue_id,
                    mapping.redmine_project_id,
                    mapping.issue_subject,
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(conn.last_insert_rowid())
        })
    }

    pub fn insert_source_record(&self, record: &SourceRecord) -> Result<i64, String> {
        self.with_conn(|conn| {
            if let Some(fp) = &record.fingerprint {
                let exists: Option<i64> = conn
                    .query_row(
                        "SELECT id FROM source_records
                         WHERE timesheet_id = ?1 AND fingerprint = ?2",
                        params![record.timesheet_id, fp],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| e.to_string())?;
                if let Some(id) = exists {
                    return Ok(id);
                }
            }
            conn.execute(
                "INSERT INTO source_records
                    (timesheet_id, source_type, external_reference, fingerprint, raw_data, processing_status)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    record.timesheet_id,
                    record.source_type,
                    record.external_reference,
                    record.fingerprint,
                    record.raw_data,
                    record.processing_status,
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(conn.last_insert_rowid())
        })
    }

    pub fn link_entry_source(&self, entry_id: i64, source_record_id: i64) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR IGNORE INTO entry_sources (entry_id, source_record_id) VALUES (?1, ?2)",
                params![entry_id, source_record_id],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn list_favourites(&self, connection_id: i64) -> Result<Vec<FavouriteIssue>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, connection_id, project_id, project_name, redmine_issue_id,
                            issue_subject, jira_reference
                     FROM favourite_issues WHERE connection_id = ?1 ORDER BY issue_subject",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![connection_id], |r| {
                    Ok(FavouriteIssue {
                        id: r.get(0)?,
                        connection_id: r.get(1)?,
                        project_id: r.get(2)?,
                        project_name: r.get(3)?,
                        redmine_issue_id: r.get(4)?,
                        issue_subject: r.get(5)?,
                        jira_reference: r.get(6)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())
        })
    }

    pub fn add_favourite(&self, fav: &FavouriteIssue) -> Result<i64, String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR IGNORE INTO favourite_issues
                    (connection_id, project_id, project_name, redmine_issue_id, issue_subject, jira_reference)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    fav.connection_id,
                    fav.project_id,
                    fav.project_name,
                    fav.redmine_issue_id,
                    fav.issue_subject,
                    fav.jira_reference,
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(conn.last_insert_rowid())
        })
    }

    pub fn remove_favourite(&self, id: i64) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM favourite_issues WHERE id = ?1", params![id])
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn touch_recent_issue(
        &self,
        issue: &RecentIssue,
        connection_id: i64,
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO recent_issues
                    (connection_id, project_id, project_name, redmine_issue_id, issue_subject, jira_reference, last_used_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, CURRENT_TIMESTAMP)
                 ON CONFLICT(connection_id, redmine_issue_id) DO UPDATE SET
                    last_used_at = CURRENT_TIMESTAMP,
                    project_name = excluded.project_name,
                    issue_subject = excluded.issue_subject,
                    jira_reference = excluded.jira_reference",
                params![
                    connection_id,
                    issue.project_id,
                    issue.project_name,
                    issue.redmine_issue_id,
                    issue.issue_subject,
                    issue.jira_reference,
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn list_recent_issues(&self, connection_id: i64) -> Result<Vec<RecentIssue>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT project_id, project_name, redmine_issue_id, issue_subject,
                            jira_reference, last_used_at
                     FROM recent_issues
                     WHERE connection_id = ?1
                     ORDER BY last_used_at DESC LIMIT 20",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![connection_id], |r| {
                    Ok(RecentIssue {
                        project_id: r.get(0)?,
                        project_name: r.get(1)?,
                        redmine_issue_id: r.get(2)?,
                        issue_subject: r.get(3)?,
                        jira_reference: r.get(4)?,
                        last_used_at: r.get(5)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())
        })
    }

    pub fn insert_submission_record(
        &self,
        timesheet_entry_id: i64,
        redmine_time_entry_id: Option<i64>,
        status: &str,
        error: Option<&str>,
        dry_run: bool,
        payload: &str,
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO submission_records
                    (timesheet_entry_id, redmine_time_entry_id, submission_status, error_message, dry_run, payload)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    timesheet_entry_id,
                    redmine_time_entry_id,
                    status,
                    error,
                    if dry_run { 1 } else { 0 },
                    payload
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn audit(&self, action: &str, entity_type: &str, entity_id: Option<i64>, detail: &str) {
        let _ = self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO audit_log (action, entity_type, entity_id, detail)
                 VALUES (?1, ?2, ?3, ?4)",
                params![action, entity_type, entity_id, detail],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(timesheet_id: i64, date: &str) -> TimesheetEntry {
        TimesheetEntry {
            id: 0,
            timesheet_id,
            entry_date: date.into(),
            project_id: Some(1),
            project_name: Some("P".into()),
            redmine_issue_id: None,
            issue_subject: None,
            jira_reference: None,
            activity_id: None,
            activity_name: None,
            hours: Some(1.0),
            description: None,
            source_type: "manual".into(),
            status: "draft".into(),
            redmine_time_entry_id: None,
            redmine_updated_on: None,
            error_message: None,
            fingerprint: None,
            proposed_issue_subject: None,
        }
    }

    fn remote(id: i64, issue_id: i64) -> RedmineTimeEntry {
        RedmineTimeEntry {
            id,
            project_id: 1,
            project_name: "P".into(),
            issue_id: Some(issue_id),
            activity_id: None,
            activity_name: None,
            hours: 1.0,
            comments: None,
            spent_on: "2026-12-21".into(),
            updated_on: None,
            user_id: None,
        }
    }

    #[test]
    fn clear_drafts_keeps_everything_that_is_not_an_unsent_draft() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(dir.path()).unwrap();
        let week = db
            .create_timesheet("2026-12-20", "2026-12-26", None)
            .unwrap()
            .id;
        db.insert_entry(&draft(week, "2026-12-21")).unwrap();
        db.insert_entry(&draft(week, "2026-12-22")).unwrap();
        for status in ["approved", "suggested", "submitted", "modified", "failed"] {
            db.insert_entry(&TimesheetEntry {
                status: status.into(),
                ..draft(week, "2026-12-21")
            })
            .unwrap();
        }
        assert_eq!(db.clear_drafts(week, Some("2026-12-21")).unwrap(), 1);
        assert_eq!(db.clear_drafts(week, None).unwrap(), 1);
        assert_eq!(db.list_entries(week).unwrap().len(), 5);
    }

    #[test]
    fn clearing_a_day_keeps_other_days_and_anything_that_may_be_in_redmine() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(dir.path()).unwrap();
        let week = db
            .create_timesheet("2026-12-20", "2026-12-26", None)
            .unwrap()
            .id;
        db.insert_entry(&draft(week, "2026-12-22")).unwrap();
        for status in ["draft", "approved", "suggested", "failed", "unknown"] {
            db.insert_entry(&TimesheetEntry {
                status: status.into(),
                ..draft(week, "2026-12-21")
            })
            .unwrap();
        }
        db.insert_entry(&TimesheetEntry {
            status: "submitted".into(),
            redmine_time_entry_id: Some(9),
            ..draft(week, "2026-12-21")
        })
        .unwrap();
        assert_eq!(db.clear_day_unsent(week, "2026-12-21").unwrap(), 4);
        let left: Vec<_> = db
            .list_entries(week)
            .unwrap()
            .into_iter()
            .map(|e| e.status)
            .collect();
        assert_eq!(left, ["unknown", "submitted", "draft"]);
    }

    #[test]
    fn refresh_fills_issue_titles_for_new_and_existing_entries() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(dir.path()).unwrap();
        let week = db
            .create_timesheet("2026-12-20", "2026-12-26", None)
            .unwrap()
            .id;
        let title = |db: &Database| db.list_entries(week).unwrap()[0].issue_subject.clone();
        let none = HashMap::new();
        let titles = HashMap::from([(7, "Daily Scrum".to_string())]);

        db.upsert_redmine_entries(week, &[remote(50, 7)], &none)
            .unwrap();
        assert_eq!(title(&db), None);
        db.upsert_redmine_entries(week, &[remote(50, 7)], &titles)
            .unwrap();
        assert_eq!(title(&db).as_deref(), Some("Daily Scrum"));
        // A failed lookup keeps the known title, but not for a different issue.
        db.upsert_redmine_entries(week, &[remote(50, 7)], &none)
            .unwrap();
        assert_eq!(title(&db).as_deref(), Some("Daily Scrum"));
        db.upsert_redmine_entries(week, &[remote(50, 8)], &none)
            .unwrap();
        assert_eq!(title(&db), None);
    }

    #[test]
    fn clear_issue_unsets_issue_and_title() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(dir.path()).unwrap();
        let week = db
            .create_timesheet("2026-12-20", "2026-12-26", None)
            .unwrap()
            .id;
        let id = db
            .insert_entry(&TimesheetEntry {
                redmine_issue_id: Some(7),
                issue_subject: Some("Old".into()),
                ..draft(week, "2026-12-21")
            })
            .unwrap();
        let update: EntryUpdate = serde_json::from_str(r#"{"clearIssue":true}"#).unwrap();
        let entry = db.update_entry(id, &update).unwrap();
        assert_eq!((entry.redmine_issue_id, entry.issue_subject), (None, None));
        assert_eq!(entry.hours, Some(1.0));
    }
}
