# WorkLedger

Personal productivity and Redmine timesheet automation.

Turn weekly work descriptions, recurring activities, Outlook/ICS meetings, and inbox JSON drops into accurate, editable Redmine time entries — with human approval before anything is submitted.

## Features (v0.1)

- Connect to Redmine (URL + API key stored in the OS keychain)
- Weekly timesheet (Sunday to Saturday) with a week picker, inline editing and unresolved items
- View existing Redmine time entries in the same grid
- Manual entry with project/issue/activity search
- Recurring activity templates (default or suggestion mode)
- TXT / CSV / XLSX work log import with validation; month files import one week at a time
- Exact JIRA-reference matching against Redmine issue titles
- Editable weekly sheet for review, laid out like Redmine's
- Dry-run preview, approved issue creation, and time-entry submission
- Edit existing Redmine entries through the same review flow
- JSON inbox folder for tools like PR Pulse
- ICS calendar import and optional Outlook (Microsoft Graph) import
- Optional AI suggestions (OpenAI-compatible endpoint; never invents hours)

## Stack

- Tauri 2 + Rust backend
- React + TypeScript frontend
- SQLite local database

## Development

```bash
npm install
npm run tauri dev
```

Useful scripts:

```bash
npm run typecheck
npm run lint
npm test
cargo test --manifest-path src-tauri/Cargo.toml
```

## First-run setup

1. Open **Settings**
2. Enter your Redmine base URL and API key (from `/my/account`)
3. Click **Test connection**, then **Save connection**
4. Open the current week and click **Refresh Redmine**

## Work log format (TXT)

```text
# Lines starting with "# " are ignored
WEEK: 2026-12-13

MONDAY
- PROJ-0021 | Authentication improvements | 2h
- PR review | 1h

WEEK: 2026-12-20

TUESDAY
- PROJ-0021 | Debugging | 2h
```

One file can hold a whole month: start each week with its own `WEEK:` line. Only lines dated in the open week are imported. Days can also be written with their date, such as `Monday 2026-12-21` or `21 Dec 2026`. **Import > Download TXT template** saves a blank file for the month.

CSV and Excel files need `date` and `hours` columns in the first row; `reference` and `description` are optional. Write dates as `YYYY-MM-DD` (Excel date cells also work).

Hours accept `2`, `1.5`, `2h30`, `45m`, and `2:30`. Values are stored and submitted as decimal hours, matching Redmine.

## Inbox integration

Drop JSON files into the app inbox folder (shown in Settings):

```json
{
  "source": "pr-pulse",
  "externalId": "acme/app#42",
  "date": "2026-12-21",
  "reference": "PROJ-0021",
  "description": "Reviewed auth PR",
  "hours": null
}
```

## Security

- Redmine API keys and AI/Outlook tokens are stored in the OS keychain
- No API credentials are embedded in the frontend bundle
- Submission requires explicit approval in the Submit view

## License

MIT
