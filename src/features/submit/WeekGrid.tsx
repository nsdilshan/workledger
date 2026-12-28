import { useEffect, useState } from 'react';
import { Check, Plus, Trash2 } from 'lucide-react';
import { api } from '@/services/tauriApi';
import { ConfirmDialog } from '@/components/ConfirmDialog';
import { IssuePicker } from '@/components/IssuePicker';
import { LookupSelect } from '@/components/LookupSelect';
import { formatDay, weekdayLabel } from '@/lib/dates';
import {
  buildGridRows,
  countOf,
  entryChanges,
  isApprovable,
  type EntryDraft,
  type GridRow,
  type Named,
} from '@/lib/entries';
import { readHours, type RedmineLookups } from '@/lib/redmine';
import type { TimesheetEntry, WeekSnapshot } from '@/types';

type RowFields = Partial<
  Pick<EntryDraft, 'project' | 'issue' | 'activity' | 'description'>
>;

interface Props {
  snapshot: WeekSnapshot;
  lookups: RedmineLookups;
  /** Runs saves one at a time, then reloads the week. False when the save failed. */
  run: (action: () => Promise<void>) => Promise<boolean>;
  onApprove: (entries: TimesheetEntry[]) => void;
}

const LEGEND = [
  ['is-draft', 'Needs approval'],
  ['is-approved', 'Will be submitted'],
  ['is-submitted', 'In Redmine'],
  ['is-failed', 'Failed or missing time'],
];

let nextRowId = 1;

interface RowDefaults {
  project: Named | null;
  activity: Named | null;
}

function blankRow(from?: GridRow, defaults?: RowDefaults): GridRow {
  return {
    project: from ? from.project : (defaults?.project ?? null),
    issue: from?.issue ?? null,
    jiraReference: from?.jiraReference ?? null,
    activity: from ? from.activity : (defaults?.activity ?? null),
    description: from?.description ?? '',
    key: `blank-${nextRowId++}`,
    cells: {},
    entries: [],
  };
}

export function WeekGrid({ snapshot, lookups, run, onApprove }: Props) {
  const [blankRows, setBlankRows] = useState<GridRow[]>([]);
  // A blank row keeps its key once it has entries, so typing across days keeps focus.
  const [keptKeys, setKeptKeys] = useState<Record<string, string>>({});
  const [deleting, setDeleting] = useState<GridRow | null>(null);
  const [defaults, setDefaults] = useState<RowDefaults>({
    project: null,
    activity: null,
  });

  useEffect(() => {
    let cancelled = false;
    api
      .getSettings()
      .then((s) => {
        if (cancelled) return;
        setDefaults({
          project:
            s.defaultProjectId != null
              ? {
                  id: s.defaultProjectId,
                  name: s.defaultProjectName ?? `Project ${s.defaultProjectId}`,
                }
              : null,
          activity:
            s.defaultActivityId != null
              ? {
                  id: s.defaultActivityId,
                  name: s.defaultActivityName ?? `Activity ${s.defaultActivityId}`,
                }
              : null,
        });
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, []);

  const timesheetId = snapshot.timesheet.id;
  const days = snapshot.days.map((d) => d.dayDate);
  const savedRows = buildGridRows(snapshot.entries, days).map((row) => ({
    ...row,
    key: keptKeys[row.key] ?? row.key,
  }));
  // A blank row gives way to its saved version only once that has loaded.
  const rows = [
    ...savedRows,
    ...blankRows.filter((blank) => !savedRows.some((r) => r.key === blank.key)),
  ];
  const unsent = (row: GridRow) => row.entries.filter((e) => !e.redmineTimeEntryId);

  function dropBlank(key: string) {
    setBlankRows((all) => all.filter((r) => r.key !== key));
  }

  function changeRow(row: GridRow, fields: RowFields) {
    if (row.entries.length === 0) {
      setBlankRows((all) =>
        all.map((r) => (r.key === row.key ? { ...r, ...fields } : r)),
      );
      return;
    }
    void run(async () => {
      for (const entry of row.entries) {
        // A new issue's row can hold a different comment per day. Only change
        // the days that had the comment shown.
        if (
          fields.description !== undefined &&
          (entry.description ?? '') !== row.description
        ) {
          continue;
        }
        const update = entryChanges(entry, fields);
        if (update) await api.updateEntry(entry.id, update);
      }
    });
  }

  function changeHours(row: GridRow, day: string, text: string): Promise<boolean> {
    const entry = row.cells[day];
    return run(async () => {
      const hours = await readHours(text);
      if (entry && hours != null) {
        const update = entryChanges(entry, { hours });
        if (update) await api.updateEntry(entry.id, update);
      } else if (entry) {
        if (entry.redmineTimeEntryId) {
          throw new Error(
            'This time is already in Redmine. Delete it there, then use Refresh Redmine.',
          );
        }
        await api.deleteEntry(entry.id);
        // Keep the row on screen so its details are not lost with its last time.
        if (row.entries.length === 1) {
          setBlankRows((all) => [
            ...all.filter((r) => r.key !== row.key),
            { ...blankRow(row), key: row.key },
          ]);
        }
      } else if (hours != null) {
        const created = await api.addManualEntry({
          timesheetId,
          entryDate: day,
          projectId: row.project?.id,
          projectName: row.project?.name,
          redmineIssueId: row.issue?.id,
          issueSubject: row.issue?.name,
          jiraReference: row.jiraReference,
          activityId: row.activity?.id,
          activityName: row.activity?.name,
          hours,
          description: row.description || null,
        });
        if (row.entries.length === 0) {
          setKeptKeys((keys) => ({ ...keys, [`entry-${created.id}`]: row.key }));
        }
      }
    });
  }

  function deleteRow(row: GridRow) {
    setDeleting(null);
    dropBlank(row.key);
    void run(async () => {
      for (const entry of unsent(row)) await api.deleteEntry(entry.id);
    });
  }

  return (
    <div className="stack">
      <div className="sheet-scroll">
        <table className="sheet">
          <colgroup>
            <col style={{ width: '6.8rem' }} />
            <col style={{ width: '10.5rem' }} />
            <col style={{ width: '6.8rem' }} />
            <col />
            {days.map((day) => (
              <col key={day} style={{ width: '3.3rem' }} />
            ))}
            <col style={{ width: '4.4rem' }} />
          </colgroup>
          <thead>
            <tr>
              <th>Project</th>
              <th>Issue</th>
              <th>Activity</th>
              <th>Comment</th>
              {days.map((day) => (
                <th key={day} className="day">
                  {weekdayLabel(day)}
                  <br />
                  {formatDay(day)}
                </th>
              ))}
              <th aria-label="Actions" />
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={row.key}>
                <td>
                  <LookupSelect
                    label="Project"
                    value={row.project}
                    options={lookups.projects}
                    onSelect={(project) => changeRow(row, { project, issue: null })}
                  />
                </td>
                <td>
                  <IssuePicker
                    value={row.issue}
                    projectId={row.project?.id ?? null}
                    placeholder={row.jiraReference ?? 'Search issue'}
                    onSelect={(issue) =>
                      changeRow(
                        row,
                        issue
                          ? {
                              issue: { id: issue.id, name: issue.subject },
                              project: { id: issue.projectId, name: issue.projectName },
                            }
                          : { issue: null },
                      )
                    }
                  />
                </td>
                <td>
                  <LookupSelect
                    label="Activity"
                    value={row.activity}
                    options={lookups.activities}
                    onSelect={(activity) => changeRow(row, { activity })}
                  />
                </td>
                <td>
                  <CommitInput
                    key={row.description}
                    className="control"
                    label="Comment"
                    title={row.description}
                    value={row.description}
                    onCommit={async (description) => {
                      changeRow(row, { description });
                      return true;
                    }}
                  />
                </td>
                {days.map((day) => {
                  const entry = row.cells[day];
                  return (
                    <td key={day}>
                      <CommitInput
                        key={`${entry?.id}-${entry?.hours}`}
                        className={`control hours ${cellClass(entry)}`}
                        label={`${weekdayLabel(day)} ${formatDay(day)} time`}
                        title={entry && (entry.errorMessage ?? entry.status)}
                        value={entry?.hours?.toFixed(2) ?? ''}
                        onCommit={(text) => changeHours(row, day, text)}
                      />
                    </td>
                  );
                })}
                <td>
                  <div
                    className="row"
                    style={{ gap: '0.25rem', justifyContent: 'flex-end' }}
                  >
                    {row.entries.some(isApprovable) && (
                      <button
                        className="btn icon"
                        aria-label="Approve row"
                        title="Approve row"
                        onClick={() => onApprove(row.entries)}
                      >
                        <Check size={15} />
                      </button>
                    )}
                    <button
                      className="btn icon"
                      aria-label="Delete row"
                      title={
                        row.entries.length > 0 && unsent(row).length === 0
                          ? 'Already in Redmine. Delete it there.'
                          : 'Delete row'
                      }
                      disabled={row.entries.length > 0 && unsent(row).length === 0}
                      onClick={() => {
                        if (row.entries.length > 0) setDeleting(row);
                        else dropBlank(row.key);
                      }}
                    >
                      <Trash2 size={15} />
                    </button>
                  </div>
                </td>
              </tr>
            ))}
            {rows.length === 0 && (
              <tr>
                <td colSpan={5 + days.length} className="muted">
                  No entries this week.
                </td>
              </tr>
            )}
          </tbody>
          <tfoot>
            <tr>
              <td colSpan={3} style={{ textAlign: 'left' }}>
                <button
                  className="btn"
                  onClick={() =>
                    setBlankRows((all) => [...all, blankRow(undefined, defaults)])
                  }
                >
                  <Plus size={14} style={{ display: 'inline', verticalAlign: '-2px' }} />{' '}
                  Add row
                </button>
              </td>
              <td style={{ textAlign: 'right' }}>
                <strong>Total: {snapshot.totalHours.toFixed(2)}</strong>
              </td>
              {snapshot.totalsByDay.map((day) => (
                <td key={day.date}>{day.hours.toFixed(2)}</td>
              ))}
              <td />
            </tr>
          </tfoot>
        </table>
      </div>
      <div className="sheet-legend">
        {LEGEND.map(([className, label]) => (
          <span key={className}>
            <span className={`hours ${className}`} />
            {label}
          </span>
        ))}
        <span>Changes save in WorkLedger as you leave a field.</span>
      </div>

      {deleting && (
        <ConfirmDialog
          title="Delete this row?"
          onCancel={() => setDeleting(null)}
          actions={[
            { label: 'Delete', danger: true, onClick: () => deleteRow(deleting) },
          ]}
        >
          This removes{' '}
          {countOf(unsent(deleting).length, 'unsent entry', 'unsent entries')} from
          WorkLedger.
          {unsent(deleting).length < deleting.entries.length &&
            ' Entries already in Redmine stay.'}
        </ConfirmDialog>
      )}
    </div>
  );
}

function cellClass(entry: TimesheetEntry | undefined): string {
  if (!entry) return '';
  return entry.hours == null ? 'is-missing' : `is-${entry.status}`;
}

/** Saves on blur or Enter; Escape or a failed save restores the old value. */
function CommitInput({
  value,
  label,
  title,
  className,
  onCommit,
}: {
  value: string;
  label: string;
  title?: string;
  className: string;
  onCommit: (text: string) => Promise<boolean>;
}) {
  const [text, setText] = useState(value);
  return (
    <input
      className={className}
      aria-label={label}
      title={title || undefined}
      value={text}
      onChange={(e) => setText(e.target.value)}
      onBlur={async () => {
        if (text.trim() === value.trim()) setText(value);
        else if (!(await onCommit(text.trim()))) setText(value);
      }}
      onKeyDown={(e) => {
        if (e.key === 'Enter') e.currentTarget.blur();
        else if (e.key === 'Escape') setText(value);
      }}
    />
  );
}
