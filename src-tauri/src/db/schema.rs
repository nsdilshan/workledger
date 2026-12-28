use chrono::{Datelike, Duration, NaiveDate, Weekday};
use rusqlite::{params, Connection, OptionalExtension};

pub fn migrate(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS connections (
            id INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            base_url TEXT NOT NULL,
            comment_max_length INTEGER NOT NULL DEFAULT 255,
            is_default INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT
        );

        CREATE TABLE IF NOT EXISTS weekly_timesheets (
            id INTEGER PRIMARY KEY,
            week_start TEXT NOT NULL UNIQUE,
            week_end TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'draft',
            connection_id INTEGER,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (connection_id) REFERENCES connections(id)
        );

        CREATE TABLE IF NOT EXISTS timesheet_days (
            id INTEGER PRIMARY KEY,
            timesheet_id INTEGER NOT NULL,
            day_date TEXT NOT NULL,
            day_type TEXT NOT NULL DEFAULT 'working',
            note TEXT,
            UNIQUE(timesheet_id, day_date),
            FOREIGN KEY (timesheet_id) REFERENCES weekly_timesheets(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS timesheet_entries (
            id INTEGER PRIMARY KEY,
            timesheet_id INTEGER NOT NULL,
            entry_date TEXT NOT NULL,
            project_id INTEGER,
            project_name TEXT,
            redmine_issue_id INTEGER,
            issue_subject TEXT,
            jira_reference TEXT,
            activity_id INTEGER,
            activity_name TEXT,
            hours REAL,
            description TEXT,
            source_type TEXT NOT NULL DEFAULT 'manual',
            status TEXT NOT NULL DEFAULT 'draft',
            redmine_time_entry_id INTEGER,
            redmine_updated_on TEXT,
            error_message TEXT,
            fingerprint TEXT,
            proposed_issue_subject TEXT,
            FOREIGN KEY (timesheet_id) REFERENCES weekly_timesheets(id) ON DELETE CASCADE
        );

        CREATE UNIQUE INDEX IF NOT EXISTS idx_entries_fingerprint
            ON timesheet_entries(timesheet_id, fingerprint)
            WHERE fingerprint IS NOT NULL;

        CREATE UNIQUE INDEX IF NOT EXISTS idx_entries_redmine_id
            ON timesheet_entries(timesheet_id, redmine_time_entry_id)
            WHERE redmine_time_entry_id IS NOT NULL;

        CREATE TABLE IF NOT EXISTS activity_templates (
            id INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            default_hours REAL,
            default_description TEXT,
            generation_mode TEXT NOT NULL DEFAULT 'default',
            applicable_days TEXT NOT NULL DEFAULT '["mon","tue","wed","thu","fri"]',
            project_id INTEGER,
            project_name TEXT,
            redmine_issue_id INTEGER,
            issue_subject TEXT,
            activity_id INTEGER,
            activity_name TEXT,
            is_active INTEGER NOT NULL DEFAULT 1
        );

        CREATE TABLE IF NOT EXISTS recurring_occurrences (
            id INTEGER PRIMARY KEY,
            timesheet_id INTEGER NOT NULL,
            template_id INTEGER NOT NULL,
            day_date TEXT NOT NULL,
            is_deleted INTEGER NOT NULL DEFAULT 0,
            UNIQUE(timesheet_id, template_id, day_date),
            FOREIGN KEY (timesheet_id) REFERENCES weekly_timesheets(id) ON DELETE CASCADE,
            FOREIGN KEY (template_id) REFERENCES activity_templates(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS week_overrides (
            id INTEGER PRIMARY KEY,
            timesheet_id INTEGER NOT NULL,
            template_id INTEGER NOT NULL,
            scope TEXT NOT NULL,
            day_date TEXT,
            description TEXT,
            FOREIGN KEY (timesheet_id) REFERENCES weekly_timesheets(id) ON DELETE CASCADE,
            FOREIGN KEY (template_id) REFERENCES activity_templates(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS issue_mappings (
            id INTEGER PRIMARY KEY,
            connection_id INTEGER NOT NULL,
            jira_reference TEXT NOT NULL,
            redmine_issue_id INTEGER NOT NULL,
            redmine_project_id INTEGER,
            issue_subject TEXT,
            UNIQUE(connection_id, jira_reference),
            FOREIGN KEY (connection_id) REFERENCES connections(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS source_records (
            id INTEGER PRIMARY KEY,
            timesheet_id INTEGER NOT NULL,
            source_type TEXT NOT NULL,
            external_reference TEXT,
            fingerprint TEXT,
            raw_data TEXT,
            processing_status TEXT NOT NULL DEFAULT 'pending',
            FOREIGN KEY (timesheet_id) REFERENCES weekly_timesheets(id) ON DELETE CASCADE
        );

        CREATE UNIQUE INDEX IF NOT EXISTS idx_source_fingerprint
            ON source_records(timesheet_id, fingerprint)
            WHERE fingerprint IS NOT NULL;

        CREATE TABLE IF NOT EXISTS entry_sources (
            entry_id INTEGER NOT NULL,
            source_record_id INTEGER NOT NULL,
            PRIMARY KEY (entry_id, source_record_id),
            FOREIGN KEY (entry_id) REFERENCES timesheet_entries(id) ON DELETE CASCADE,
            FOREIGN KEY (source_record_id) REFERENCES source_records(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS submission_records (
            id INTEGER PRIMARY KEY,
            timesheet_entry_id INTEGER NOT NULL,
            redmine_time_entry_id INTEGER,
            submission_status TEXT NOT NULL,
            error_message TEXT,
            dry_run INTEGER NOT NULL DEFAULT 0,
            payload TEXT,
            submitted_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (timesheet_entry_id) REFERENCES timesheet_entries(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS favourite_issues (
            id INTEGER PRIMARY KEY,
            connection_id INTEGER NOT NULL,
            project_id INTEGER NOT NULL,
            project_name TEXT NOT NULL,
            redmine_issue_id INTEGER NOT NULL,
            issue_subject TEXT NOT NULL,
            jira_reference TEXT,
            UNIQUE(connection_id, redmine_issue_id),
            FOREIGN KEY (connection_id) REFERENCES connections(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS recent_issues (
            id INTEGER PRIMARY KEY,
            connection_id INTEGER NOT NULL,
            project_id INTEGER NOT NULL,
            project_name TEXT NOT NULL,
            redmine_issue_id INTEGER NOT NULL,
            issue_subject TEXT NOT NULL,
            jira_reference TEXT,
            last_used_at TEXT DEFAULT CURRENT_TIMESTAMP,
            UNIQUE(connection_id, redmine_issue_id),
            FOREIGN KEY (connection_id) REFERENCES connections(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS audit_log (
            id INTEGER PRIMARY KEY,
            action TEXT NOT NULL,
            entity_type TEXT NOT NULL,
            entity_id INTEGER,
            detail TEXT,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP
        );
        "#,
    )
    .map_err(|e| format!("Migration failed: {e}"))?;
    Ok(())
}

const SUNDAY_WEEKS_VERSION: i64 = 1;

pub fn needs_sunday_weeks(conn: &Connection) -> Result<bool, String> {
    conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
        .map(|version| version < SUNDAY_WEEKS_VERSION)
        .map_err(|e| e.to_string())
}

/// Weeks used to run Monday to Sunday. Move each one back a day and hand its
/// last Sunday, with everything on it, to the following week.
pub fn shift_weeks_to_sunday(conn: &Connection) -> Result<(), String> {
    shift_weeks(conn).map_err(|e| format!("Moving weeks to a Sunday start failed: {e}"))
}

fn shift_weeks(conn: &Connection) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    let iso = |date: NaiveDate| date.format("%Y-%m-%d").to_string();

    let sheets = tx
        .prepare("SELECT id, week_start, connection_id FROM weekly_timesheets ORDER BY week_start")?
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<i64>>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut shifted = Vec::new();
    for (id, start, connection_id) in sheets {
        let Some(monday) = NaiveDate::parse_from_str(&start, "%Y-%m-%d")
            .ok()
            .filter(|d| d.weekday() == Weekday::Mon)
        else {
            continue;
        };
        let first = iso(monday - Duration::days(1));
        tx.execute(
            "UPDATE weekly_timesheets SET week_start = ?1, week_end = ?2 WHERE id = ?3",
            params![first, iso(monday + Duration::days(5)), id],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO timesheet_days (timesheet_id, day_date) VALUES (?1, ?2)",
            params![id, first],
        )?;
        shifted.push((id, monday + Duration::days(6), connection_id));
    }

    for (id, sunday, connection_id) in shifted {
        let day = iso(sunday);
        let has_content: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM timesheet_entries
                            WHERE timesheet_id = ?1 AND entry_date = ?2)
                 OR EXISTS (SELECT 1 FROM timesheet_days
                            WHERE timesheet_id = ?1 AND day_date = ?2
                              AND (day_type <> 'working' OR note IS NOT NULL))",
            params![id, day],
            |r| r.get(0),
        )?;
        let mut target: Option<i64> = tx
            .query_row(
                "SELECT id FROM weekly_timesheets WHERE week_start = ?1",
                params![day],
                |r| r.get(0),
            )
            .optional()?;
        if target.is_none() && has_content {
            tx.execute(
                "INSERT INTO weekly_timesheets (week_start, week_end, connection_id)
                 VALUES (?1, ?2, ?3)",
                params![day, iso(sunday + Duration::days(6)), connection_id],
            )?;
            let new_id = tx.last_insert_rowid();
            for i in 0..7 {
                tx.execute(
                    "INSERT INTO timesheet_days (timesheet_id, day_date) VALUES (?1, ?2)",
                    params![new_id, iso(sunday + Duration::days(i))],
                )?;
            }
            target = Some(new_id);
        }
        if let Some(target) = target {
            tx.execute(
                "UPDATE timesheet_days AS d SET day_type = old.day_type, note = old.note
                 FROM timesheet_days AS old
                 WHERE old.timesheet_id = ?1 AND old.day_date = ?3
                   AND d.timesheet_id = ?2 AND d.day_date = ?3",
                params![id, target, day],
            )?;
            for (table, column) in [
                ("timesheet_entries", "entry_date"),
                ("recurring_occurrences", "day_date"),
                ("week_overrides", "day_date"),
            ] {
                tx.execute(
                    &format!(
                        "UPDATE OR IGNORE {table} SET timesheet_id = ?2
                         WHERE timesheet_id = ?1 AND {column} = ?3"
                    ),
                    params![id, target, day],
                )?;
            }
        }
        tx.execute(
            "DELETE FROM timesheet_days WHERE timesheet_id = ?1 AND day_date = ?2",
            params![id, day],
        )?;
    }

    tx.pragma_update(None, "user_version", SUNDAY_WEEKS_VERSION)?;
    tx.commit()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monday_week(conn: &Connection, id: i64, start: &str) {
        let monday = NaiveDate::parse_from_str(start, "%Y-%m-%d").unwrap();
        conn.execute(
            "INSERT INTO weekly_timesheets (id, week_start, week_end) VALUES (?1, ?2, ?3)",
            params![id, start, (monday + Duration::days(6)).to_string()],
        )
        .unwrap();
        for i in 0..7 {
            conn.execute(
                "INSERT INTO timesheet_days (timesheet_id, day_date) VALUES (?1, ?2)",
                params![id, (monday + Duration::days(i)).to_string()],
            )
            .unwrap();
        }
    }

    fn entry(conn: &Connection, sheet: i64, date: &str) -> i64 {
        conn.execute(
            "INSERT INTO timesheet_entries (timesheet_id, entry_date) VALUES (?1, ?2)",
            params![sheet, date],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    #[test]
    fn sundays_move_to_the_following_week() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        migrate(&conn).unwrap();
        assert!(needs_sunday_weeks(&conn).unwrap());
        monday_week(&conn, 2, "2026-12-14");
        monday_week(&conn, 1, "2026-12-21");
        let monday = entry(&conn, 2, "2026-12-14");
        let middle_sunday = entry(&conn, 2, "2026-12-20");
        let last_sunday = entry(&conn, 1, "2026-12-27");
        conn.execute(
            "UPDATE timesheet_days SET day_type = 'holiday' WHERE day_date = '2026-12-20'",
            [],
        )
        .unwrap();

        shift_weeks_to_sunday(&conn).unwrap();
        assert!(!needs_sunday_weeks(&conn).unwrap());

        // Every entry and day sits in a sheet whose range contains it.
        let strays: i64 = conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM timesheet_entries e JOIN weekly_timesheets w
                           ON w.id = e.timesheet_id
                          WHERE e.entry_date NOT BETWEEN w.week_start AND w.week_end)
                      + (SELECT COUNT(*) FROM timesheet_days d JOIN weekly_timesheets w
                           ON w.id = d.timesheet_id
                          WHERE d.day_date NOT BETWEEN w.week_start AND w.week_end)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(strays, 0);

        let week_of = |id: i64| -> String {
            conn.query_row(
                "SELECT w.week_start FROM timesheet_entries e
                 JOIN weekly_timesheets w ON w.id = e.timesheet_id WHERE e.id = ?1",
                params![id],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(week_of(monday), "2026-12-13");
        assert_eq!(week_of(middle_sunday), "2026-12-20");
        assert_eq!(week_of(last_sunday), "2026-12-27");

        let days: Vec<(i64, i64)> = conn
            .prepare("SELECT timesheet_id, COUNT(*) FROM timesheet_days GROUP BY timesheet_id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(days.len(), 3);
        assert!(days.iter().all(|(_, count)| *count == 7));

        let holiday: String = conn
            .query_row(
                "SELECT day_type FROM timesheet_days
                 WHERE day_date = '2026-12-20' AND timesheet_id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(holiday, "holiday");
    }
}
