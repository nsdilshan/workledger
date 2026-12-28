import { describe, expect, it } from 'vitest';
import {
  buildGridRows,
  entryChanges,
  entryTitle,
  isApplied,
  toDraft,
  truncate,
} from './entries';
import type { TimesheetEntry } from '@/types';

function entry(overrides: Partial<TimesheetEntry>): TimesheetEntry {
  return {
    id: 1,
    timesheetId: 1,
    entryDate: '2026-12-21',
    projectId: 10,
    projectName: 'Conarc',
    redmineIssueId: 2480,
    issueSubject: 'Daily Scrum',
    activityId: 5,
    activityName: 'Meeting',
    hours: 0.5,
    description: 'Daily Stand up',
    sourceType: 'redmine',
    status: 'submitted',
    ...overrides,
  };
}

const DAYS = ['2026-12-20', '2026-12-21', '2026-12-22'];

describe('entryTitle', () => {
  it('falls back to the issue number when the title is unknown', () => {
    expect(entryTitle(entry({}))).toBe('#2480: Daily Scrum');
    expect(entryTitle(entry({ issueSubject: null }))).toBe('#2480');
    expect(entryTitle(entry({ redmineIssueId: null, issueSubject: null }))).toBe(
      'No issue',
    );
  });
});

describe('truncate', () => {
  it('never exceeds the limit', () => {
    expect(truncate('short', 10)).toBe('short');
    expect(truncate('a long project name', 10)).toBe('a long pr…');
  });
});

describe('entryChanges', () => {
  it('returns null when nothing changed', () => {
    const original = entry({});
    expect(entryChanges(original, { ...toDraft(original), hours: 0.5 })).toBeNull();
  });

  it('sends only the changed fields', () => {
    expect(entryChanges(entry({}), { hours: 1 })).toEqual({ hours: 1 });
    expect(entryChanges(entry({}), { hours: null })).toEqual({ clearHours: true });
    expect(entryChanges(entry({}), { issue: null })).toEqual({ clearIssue: true });
    expect(entryChanges(entry({}), { description: '' })).toEqual({ description: '' });
  });
});

describe('buildGridRows', () => {
  it('puts the same work on different days in one row', () => {
    const rows = buildGridRows(
      [entry({ id: 1 }), entry({ id: 2, entryDate: '2026-12-22' })],
      DAYS,
    );
    expect(rows).toHaveLength(1);
    expect(Object.keys(rows[0]?.cells ?? {})).toEqual(['2026-12-21', '2026-12-22']);
  });

  it('splits rows by comment and by repeated day', () => {
    const rows = buildGridRows(
      [entry({ id: 1 }), entry({ id: 2 }), entry({ id: 3, description: 'Other' })],
      DAYS,
    );
    expect(rows.map((r) => r.entries.map((e) => e.id))).toEqual([[1], [2], [3]]);
  });

  it('groups a multi-day unmatched JIRA issue into one row even with different comments', () => {
    const rows = buildGridRows(
      [
        entry({
          id: 1,
          entryDate: '2026-12-21',
          redmineIssueId: null,
          issueSubject: null,
          jiraReference: 'JIRA-123',
          description: 'Day 1 work',
        }),
        entry({
          id: 2,
          entryDate: '2026-12-22',
          redmineIssueId: null,
          issueSubject: null,
          jiraReference: 'jira-123',
          description: 'Day 2 work',
        }),
      ],
      DAYS,
    );
    expect(rows).toHaveLength(1);
    expect(rows[0]?.entries.map((e) => e.id)).toEqual([1, 2]);
  });

  it('leaves suggestions out, so editing a row cannot accept them', () => {
    const suggestion = entry({ id: 1, status: 'suggested' });
    const draft = entry({ id: 2, status: 'draft', fingerprint: 'accepted:1' });
    const rows = buildGridRows([suggestion, draft], DAYS);
    expect(rows.map((r) => r.entries.map((e) => e.id))).toEqual([[2]]);
    expect(isApplied(suggestion, [suggestion, draft])).toBe(true);
    expect(isApplied(suggestion, [suggestion])).toBe(false);
  });

  it('ignores entries outside the week', () => {
    expect(buildGridRows([entry({ entryDate: '2026-11-01' })], DAYS)).toEqual([]);
  });
});
