import { useState, type KeyboardEvent } from 'react';
import { api } from '@/services/tauriApi';
import { IssuePicker } from '@/components/IssuePicker';
import { LookupSelect } from '@/components/LookupSelect';
import { formatHours } from '@/lib/dates';
import { entryChanges, entryTitle, errorText, toDraft, truncate } from '@/lib/entries';
import { readHours, type RedmineLookups } from '@/lib/redmine';
import type { TimesheetEntry } from '@/types';

const PROJECT_CHARS = 45;

interface Props {
  entries: TimesheetEntry[];
  lookups: RedmineLookups;
  weekStart: string;
  weekEnd: string;
  editingId: number | null;
  onEdit: (id: number | null) => void;
  onSaved: () => Promise<void>;
  onAccept: (id: number) => void;
  onDelete: (id: number) => void;
}

export function EntryTable(props: Props) {
  const { entries, editingId, onEdit, onAccept, onDelete } = props;
  return (
    <table className="entry-table">
      <colgroup>
        <col style={{ width: '23%' }} />
        <col />
        <col style={{ width: '16%' }} />
        <col style={{ width: '5.5rem' }} />
        <col style={{ width: '10.5rem' }} />
      </colgroup>
      <thead>
        <tr>
          <th>Project</th>
          <th>Issue and description</th>
          <th>Activity type</th>
          <th>Time</th>
          <th aria-label="Actions" />
        </tr>
      </thead>
      <tbody>
        {entries.map((entry) =>
          entry.id === editingId ? (
            <EditRow key={entry.id} {...props} entry={entry} />
          ) : (
            <tr key={entry.id}>
              <td title={entry.projectName ?? undefined}>
                {entry.projectName ? (
                  truncate(entry.projectName, PROJECT_CHARS)
                ) : (
                  <span className="muted">No project</span>
                )}
              </td>
              <td>
                <div>{entryTitle(entry)}</div>
                <div className="muted">
                  {entry.description}{' '}
                  <span className={`badge ${entry.redmineTimeEntryId ? 'green' : ''}`}>
                    {statusLabel(entry)}
                  </span>
                </div>
                {entry.errorMessage && <div className="error">{entry.errorMessage}</div>}
              </td>
              <td>{entry.activityName ?? <span className="muted">Not set</span>}</td>
              <td>
                <strong>{formatHours(entry.hours)}</strong>
              </td>
              <td>
                <div className="cell-actions">
                  {entry.status === 'suggested' && (
                    <button className="btn" onClick={() => onAccept(entry.id)}>
                      Accept
                    </button>
                  )}
                  <button className="btn" onClick={() => onEdit(entry.id)}>
                    Edit
                  </button>
                  {entry.status !== 'submitted' && (
                    <button className="btn" onClick={() => onDelete(entry.id)}>
                      Delete
                    </button>
                  )}
                </div>
              </td>
            </tr>
          ),
        )}
      </tbody>
    </table>
  );
}

function statusLabel(entry: TimesheetEntry): string {
  if (entry.status === 'submitted') return 'In Redmine';
  if (entry.redmineTimeEntryId) return `In Redmine, ${entry.status}`;
  return `${entry.sourceType}, ${entry.status}`;
}

function EditRow({
  entry,
  lookups,
  weekStart,
  weekEnd,
  onEdit,
  onSaved,
}: Props & { entry: TimesheetEntry }) {
  const [draft, setDraft] = useState(() => toDraft(entry));
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function save() {
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      const update = entryChanges(entry, {
        ...draft,
        hours: await readHours(draft.hours),
      });
      if (update) {
        await api.updateEntry(entry.id, update);
        await onSaved();
      }
      onEdit(null);
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  }

  function onKeyDown(e: KeyboardEvent) {
    if (e.key === 'Escape') onEdit(null);
    else if (e.key === 'Enter' && e.target instanceof HTMLInputElement) void save();
  }

  return (
    <tr onKeyDown={onKeyDown}>
      <td>
        <div className="cell-stack">
          <LookupSelect
            label="Project"
            value={draft.project}
            options={lookups.projects}
            onSelect={(project) => setDraft({ ...draft, project, issue: null })}
          />
          <input
            className="control"
            type="date"
            aria-label="Date"
            min={weekStart}
            max={weekEnd}
            value={draft.entryDate}
            onChange={(e) => setDraft({ ...draft, entryDate: e.target.value })}
          />
        </div>
      </td>
      <td>
        <div className="cell-stack">
          <IssuePicker
            value={draft.issue}
            projectId={draft.project?.id ?? null}
            onSelect={(issue) =>
              setDraft({
                ...draft,
                issue: issue && { id: issue.id, name: issue.subject },
                project: issue
                  ? { id: issue.projectId, name: issue.projectName }
                  : draft.project,
              })
            }
          />
          <input
            className="control"
            aria-label="Description"
            placeholder="Description"
            autoFocus
            value={draft.description}
            onChange={(e) => setDraft({ ...draft, description: e.target.value })}
          />
          {error && <div className="error">{error}</div>}
        </div>
      </td>
      <td>
        <LookupSelect
          label="Activity type"
          value={draft.activity}
          options={lookups.activities}
          onSelect={(activity) => setDraft({ ...draft, activity })}
        />
      </td>
      <td>
        <input
          className="control"
          aria-label="Time"
          placeholder="2h30"
          value={draft.hours}
          onChange={(e) => setDraft({ ...draft, hours: e.target.value })}
        />
      </td>
      <td>
        <div className="cell-actions">
          <button className="btn primary" disabled={busy} onClick={() => void save()}>
            Save
          </button>
          <button className="btn" onClick={() => onEdit(null)}>
            Cancel
          </button>
        </div>
      </td>
    </tr>
  );
}
