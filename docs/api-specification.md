# WorkLedger command API

All UI actions go through Tauri commands. Secrets never leave the Rust side except into the OS keychain.

## Connection

| Command | Purpose |
| --- | --- |
| `save_connection` | Save Redmine URL + keychain API key |
| `test_redmine_connection` | Validate credentials via `/users/current.json` |
| `list_projects` | `GET /projects.json` (paginated) |
| `search_issues` | `GET /issues.json?status_id=*&subject=~query` |
| `list_activities` | `GET /enumerations/time_entry_activities.json` |

## Timesheet

| Command | Purpose |
| --- | --- |
| `open_week` | Create or open the Sun–Sat week containing a date |
| `refresh_week` | Load existing Redmine time entries into the grid |
| `set_day_type` | Mark working / leave / holiday |
| `add_manual_entry` / `update_entry` / `delete_entry` | Draft management |
| `generate_recurring` | Apply active templates |
| `clear_drafts` | Delete unsent drafts for a day or the week |
| `preview_worklog` | Validate a TXT / CSV / XLSX work log and split its lines by week |
| `import_worklog` | Import the lines dated in the open week |
| `export_worklog_template` | Save a blank month work log via the system dialog |
| `match_all_issues` | Exact JIRA reference matching |
| `preview_submission` / `submit_timesheet` | Dry-run and real submit |
| `import_inbox` / `import_ics` / `import_outlook` | Secondary sources |
| `request_ai_suggestion` | Optional AI help |

## Redmine write payloads

Create:

```json
{ "time_entry": { "issue_id": 214, "spent_on": "2026-12-21", "hours": 2.5, "activity_id": 8, "comments": "..." } }
```

Update:

```json
{ "time_entry": { "hours": 3.0, "comments": "...", "spent_on": "2026-12-21" } }
```
