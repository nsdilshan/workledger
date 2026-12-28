# Architecture

WorkLedger is a Tauri desktop app.

- **React UI** renders week/import/recurring/submit/settings views and calls typed Tauri commands
- **Rust backend** owns SQLite, OS keychain secrets, Redmine/Graph/AI HTTP calls, and approval enforcement
- **SQLite** stores timesheets, entries, templates, mappings, source records, submissions, and audit log
- **Source records stay separate** from final timesheet entries; many sources can contribute to one entry

## Module map

| Module | Responsibility |
| --- | --- |
| `redmine` | REST client, pagination, create/update time entries and issues |
| `timesheet` | Week open/create, snapshot, reports |
| `matching` | Exact JIRA reference matching and hours parsing |
| `sources/worklog` | TXT/CSV/XLSX parsing and import |
| `sources/recurring` | Template generation and occurrence deletion memory |
| `sources/inbox` | JSON inbox import |
| `sources/calendar` | ICS + Outlook Graph import and consolidation |
| `submission` | Dry-run preview, approval-gated submit, duplicate/timeout handling |
| `ai` | Optional OpenAI-compatible suggestions |

## Submission safety

1. Entry must be `approved` or `modified`
2. Dry-run can preview payloads with no writes
3. Missing issues are created only after approval
4. Creates check existing Redmine entries for duplicates
5. Timeouts mark entries `unknown` and require resolve-before-retry
