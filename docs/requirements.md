# WorkLedger requirements

## Product objective

Turn weekly work descriptions, recurring activities, and calendar meetings into accurate, editable Redmine time entries with minimal manual effort and mandatory human approval before submission.

## Non-negotiables

- Every source feeds the same weekly timesheet engine
- No automatic Redmine writes without approval
- Incomplete or unparsed work-log lines are never silently discarded
- Hours are decimal hours, matching Redmine persistence
- Leave/holiday days suppress recurring generation and missing-hours warnings

## Definition of done (manual checklist)

1. Import valid TXT — all tasks parsed
2. Import Excel — dates and hours preserved
3. Existing JIRA ID — correct Redmine issue matched
4. Missing JIRA ID — new issue proposal generated
5. Recurring default — daily draft entries generated
6. Recurring suggestion — suggestions only
7. Delete one occurrence — other days unaffected
8. Weekly description — inherited by daily entries
9. Daily override — overrides weekly description
10. Manual project/issue search works
11. Outlook/ICS import consolidates meetings
12. Duplicate import does not duplicate entries
13. Partial submission failure leaves successes retained and failures retryable
14. Existing Redmine entries appear in the weekly grid and can be edited with approval
