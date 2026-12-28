import { useState, type FormEvent } from 'react';
import { api } from '@/services/tauriApi';
import { IssuePicker } from '@/components/IssuePicker';
import { LookupSelect } from '@/components/LookupSelect';
import { formatDay, weekdayLabel } from '@/lib/dates';
import { errorText, type EntryDraft } from '@/lib/entries';
import { readHours, type RedmineLookups } from '@/lib/redmine';

const EMPTY: Omit<EntryDraft, 'entryDate'> = {
  project: null,
  issue: null,
  activity: null,
  description: '',
  hours: '',
};

interface Props {
  timesheetId: number;
  date: string;
  lookups: RedmineLookups;
  onAdded: () => Promise<void>;
}

export function ManualEntryForm({ timesheetId, date, lookups, onAdded }: Props) {
  const [form, setForm] = useState(EMPTY);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const isEmpty =
    !form.project && !form.issue && !form.description.trim() && !form.hours.trim();

  async function add(e: FormEvent) {
    e.preventDefault();
    if (busy || isEmpty) return;
    setBusy(true);
    setError(null);
    try {
      await api.addManualEntry({
        timesheetId,
        entryDate: date,
        projectId: form.project?.id,
        projectName: form.project?.name,
        redmineIssueId: form.issue?.id,
        issueSubject: form.issue?.name,
        activityId: form.activity?.id,
        activityName: form.activity?.name,
        hours: await readHours(form.hours),
        description: form.description.trim() || null,
      });
      setForm(EMPTY);
      await onAdded();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <form className="panel stack" onSubmit={(e) => void add(e)}>
      <h2>Add manual entry</h2>
      <div className="manual-grid">
        <label style={{ gridColumn: 'span 4' }}>
          Project
          <LookupSelect
            label="Select project"
            value={form.project}
            options={lookups.projects}
            onSelect={(project) => setForm({ ...form, project, issue: null })}
          />
        </label>
        <label style={{ gridColumn: 'span 8' }}>
          Issue
          <IssuePicker
            value={form.issue}
            projectId={form.project?.id ?? null}
            onSelect={(issue) =>
              setForm({
                ...form,
                issue: issue && { id: issue.id, name: issue.subject },
                project: issue
                  ? { id: issue.projectId, name: issue.projectName }
                  : form.project,
              })
            }
          />
        </label>
        <label style={{ gridColumn: 'span 3' }}>
          Activity type
          <LookupSelect
            label="Select activity"
            value={form.activity}
            options={lookups.activities}
            onSelect={(activity) => setForm({ ...form, activity })}
          />
        </label>
        <label style={{ gridColumn: 'span 2' }}>
          Time
          <input
            className="control"
            placeholder="2h30"
            value={form.hours}
            onChange={(e) => setForm({ ...form, hours: e.target.value })}
          />
        </label>
        <label style={{ gridColumn: 'span 7' }}>
          Description
          <input
            className="control"
            value={form.description}
            onChange={(e) => setForm({ ...form, description: e.target.value })}
          />
        </label>
      </div>
      <div className="row">
        <button className="btn primary" type="submit" disabled={busy || isEmpty}>
          Add to {weekdayLabel(date)} {formatDay(date)}
        </button>
        {error && <span className="error">{error}</span>}
      </div>
    </form>
  );
}
