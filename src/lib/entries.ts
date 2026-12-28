import type { EntryUpdate, TimesheetEntry } from '@/types';

export interface Named {
  id: number;
  name: string;
}

/** The editable fields of an entry, as held by a form. */
export interface EntryDraft {
  entryDate: string;
  project: Named | null;
  issue: Named | null;
  activity: Named | null;
  description: string;
  hours: string;
}

export interface GridRow {
  key: string;
  project: Named | null;
  issue: Named | null;
  jiraReference: string | null;
  activity: Named | null;
  description: string;
  /** Entries by ISO date. */
  cells: Record<string, TimesheetEntry>;
  entries: TimesheetEntry[];
}

export function truncate(text: string, max: number): string {
  return text.length <= max ? text : `${text.slice(0, max - 1).trimEnd()}…`;
}

export function countOf(n: number, one: string, many: string): string {
  return `${n} ${n === 1 ? one : many}`;
}

export function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export function issueLabel(issue: Named): string {
  return issue.name ? `#${issue.id}: ${issue.name}` : `#${issue.id}`;
}

export function entryTitle(entry: TimesheetEntry): string {
  const issue = issueOf(entry);
  if (issue) return issueLabel(issue);
  return (
    entry.issueSubject ?? entry.jiraReference ?? entry.proposedIssueSubject ?? 'No issue'
  );
}

export function projectOf(entry: TimesheetEntry): Named | null {
  return entry.projectId
    ? { id: entry.projectId, name: entry.projectName ?? `Project ${entry.projectId}` }
    : null;
}

export function issueOf(entry: TimesheetEntry): Named | null {
  return entry.redmineIssueId
    ? { id: entry.redmineIssueId, name: entry.issueSubject ?? '' }
    : null;
}

export function activityOf(entry: TimesheetEntry): Named | null {
  return entry.activityId
    ? { id: entry.activityId, name: entry.activityName ?? `Activity ${entry.activityId}` }
    : null;
}

export function toDraft(entry: TimesheetEntry): EntryDraft {
  return {
    entryDate: entry.entryDate,
    project: projectOf(entry),
    issue: issueOf(entry),
    activity: activityOf(entry),
    description: entry.description ?? '',
    hours: entry.hours == null ? '' : String(entry.hours),
  };
}

/**
 * Only the fields that changed, or null when nothing did. Saving an unchanged
 * entry would mark a submitted one as modified.
 */
export function entryChanges(
  entry: TimesheetEntry,
  draft: Partial<Omit<EntryDraft, 'hours'>> & { hours?: number | null },
): EntryUpdate | null {
  const update: EntryUpdate = {};
  if (draft.entryDate && draft.entryDate !== entry.entryDate) {
    update.entryDate = draft.entryDate;
  }
  if (draft.project && draft.project.id !== entry.projectId) {
    update.projectId = draft.project.id;
    update.projectName = draft.project.name;
  }
  if (draft.issue === null && entry.redmineIssueId) {
    update.clearIssue = true;
  } else if (draft.issue && draft.issue.id !== entry.redmineIssueId) {
    update.redmineIssueId = draft.issue.id;
    update.issueSubject = draft.issue.name;
  }
  if (draft.activity && draft.activity.id !== entry.activityId) {
    update.activityId = draft.activity.id;
    update.activityName = draft.activity.name;
  }
  if (
    draft.description !== undefined &&
    draft.description !== (entry.description ?? '')
  ) {
    update.description = draft.description;
  }
  if (draft.hours !== undefined && draft.hours !== (entry.hours ?? null)) {
    if (draft.hours === null) update.clearHours = true;
    else update.hours = draft.hours;
  }
  return Object.keys(update).length > 0 ? update : null;
}

/** Suggestions are only offers; they are not part of the week until applied. */
export function isSuggestion(entry: TimesheetEntry): boolean {
  return entry.status === 'suggested';
}

/** Whether a suggestion already has a draft in the week. */
export function isApplied(
  suggestion: TimesheetEntry,
  entries: TimesheetEntry[],
): boolean {
  return entries.some((e) => e.fingerprint === `accepted:${suggestion.id}`);
}

/**
 * Group entries the way Redmine's weekly sheet does: one row per project,
 * issue, activity and comment. A second entry on the same day gets its own row.
 */
export function buildGridRows(entries: TimesheetEntry[], days: string[]): GridRow[] {
  const groups = new Map<string, GridRow[]>();
  const rows: GridRow[] = [];
  const ordered = entries
    .filter((e) => days.includes(e.entryDate) && !isSuggestion(e))
    .sort((a, b) => a.id - b.id);
  for (const entry of ordered) {
    const jiraReference = entry.redmineIssueId ? null : (entry.jiraReference ?? null);
    const newIssueKey = !entry.redmineIssueId
      ? (jiraReference?.trim().toUpperCase() ??
        entry.proposedIssueSubject?.trim().toLowerCase() ??
        null)
      : null;
    const group = JSON.stringify([
      entry.projectId ?? null,
      entry.redmineIssueId ?? null,
      newIssueKey,
      entry.activityId ?? null,
      newIssueKey ? null : (entry.description ?? ''),
    ]);
    const siblings = groups.get(group) ?? [];
    groups.set(group, siblings);
    let row = siblings.find((r) => !r.cells[entry.entryDate]);
    if (!row) {
      row = {
        // The lowest entry id stays the same while the row is edited.
        key: `entry-${entry.id}`,
        project: projectOf(entry),
        issue: issueOf(entry),
        jiraReference,
        activity: activityOf(entry),
        description: entry.description ?? '',
        cells: {},
        entries: [],
      };
      siblings.push(row);
      rows.push(row);
    }
    row.cells[entry.entryDate] = entry;
    row.entries.push(entry);
  }
  return rows;
}

/** Entries that still need the user's approval and are complete enough for it. */
export function isApprovable(entry: TimesheetEntry): boolean {
  return entry.hours != null && ['draft', 'failed', 'unknown'].includes(entry.status);
}

/** Entries the next submit will send. */
export function isReadyToSubmit(entry: TimesheetEntry): boolean {
  return entry.status === 'approved' || entry.status === 'modified';
}
