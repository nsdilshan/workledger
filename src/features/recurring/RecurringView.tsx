import { useEffect, useState } from 'react';
import { IssuePicker } from '@/components/IssuePicker';
import { LookupSelect } from '@/components/LookupSelect';
import { api } from '@/services/tauriApi';
import { errorText, issueLabel, type Named } from '@/lib/entries';
import { useRedmineLookups } from '@/lib/redmine';
import type { ActivityTemplate, WeekSnapshot } from '@/types';

const DAYS = [
  ['sun', 'Sun'],
  ['mon', 'Mon'],
  ['tue', 'Tue'],
  ['wed', 'Wed'],
  ['thu', 'Thu'],
  ['fri', 'Fri'],
  ['sat', 'Sat'],
] as const;

interface Props {
  snapshot: WeekSnapshot | null;
  onChange: (snap: WeekSnapshot) => void;
}

function emptyTemplate(): ActivityTemplate {
  return {
    id: 0,
    name: '',
    defaultHours: 0.5,
    defaultDescription: '',
    generationMode: 'default',
    applicableDays: ['mon', 'tue', 'wed', 'thu', 'fri'],
    projectId: null,
    projectName: null,
    redmineIssueId: null,
    issueSubject: null,
    activityId: null,
    activityName: null,
    isActive: true,
  };
}

function projectOf(t: ActivityTemplate): Named | null {
  return t.projectId
    ? { id: t.projectId, name: t.projectName ?? `Project ${t.projectId}` }
    : null;
}

function issueOf(t: ActivityTemplate): Named | null {
  return t.redmineIssueId ? { id: t.redmineIssueId, name: t.issueSubject ?? '' } : null;
}

function activityOf(t: ActivityTemplate): Named | null {
  return t.activityId
    ? { id: t.activityId, name: t.activityName ?? `Activity ${t.activityId}` }
    : null;
}

export function RecurringView({ snapshot, onChange }: Props) {
  const lookups = useRedmineLookups();
  const [templates, setTemplates] = useState<ActivityTemplate[]>([]);
  const [draft, setDraft] = useState(emptyTemplate);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [weeklyOverride, setWeeklyOverride] = useState('');
  const [overrideTemplateId, setOverrideTemplateId] = useState<number | null>(null);

  async function reload() {
    setTemplates(await api.listTemplates());
  }

  useEffect(() => {
    void reload().catch((e) => setError(errorText(e)));
  }, []);

  useEffect(() => {
    if (templates.length === 0) {
      setOverrideTemplateId(null);
      return;
    }
    setOverrideTemplateId((current) =>
      current && templates.some((t) => t.id === current) ? current : templates[0]!.id,
    );
  }, [templates]);

  async function save() {
    if (busy || !draft.name.trim()) return;
    setBusy(true);
    setError(null);
    setMessage(null);
    try {
      await api.saveTemplate({
        ...draft,
        name: draft.name.trim(),
        defaultDescription: draft.defaultDescription?.trim() || null,
      });
      setDraft(emptyTemplate());
      await reload();
      setMessage('Template saved.');
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  async function remove(id: number) {
    setError(null);
    try {
      await api.deleteTemplate(id);
      if (draft.id === id) setDraft(emptyTemplate());
      await reload();
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function generate() {
    if (!snapshot) return;
    setError(null);
    try {
      onChange(await api.generateRecurring(snapshot.timesheet.id));
      setMessage('Recurring activities generated for the open week.');
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function saveOverride() {
    if (!snapshot || !overrideTemplateId || !weeklyOverride.trim()) return;
    setError(null);
    try {
      await api.saveWeekOverride({
        id: 0,
        timesheetId: snapshot.timesheet.id,
        templateId: overrideTemplateId,
        scope: 'weekly',
        dayDate: null,
        description: weeklyOverride.trim(),
      });
      setMessage('Weekly description override saved.');
    } catch (e) {
      setError(errorText(e));
    }
  }

  return (
    <div className="stack">
      <div className="page-head">
        <div>
          <h1 className="page-title">Recurring activities</h1>
          <p className="muted">
            Defaults load every week. Suggestions wait for acceptance.
          </p>
        </div>
        <button
          className="btn primary"
          disabled={!snapshot}
          onClick={() => void generate()}
        >
          Generate for open week
        </button>
      </div>

      <section className="panel stack">
        <h2>{draft.id ? 'Edit template' : 'New template'}</h2>
        <div className="manual-grid">
          <label style={{ gridColumn: 'span 5' }}>
            Name
            <input
              className="control"
              value={draft.name}
              placeholder="Daily Scrum"
              onChange={(e) => setDraft({ ...draft, name: e.target.value })}
            />
          </label>
          <label style={{ gridColumn: 'span 2' }}>
            Hours
            <input
              className="control"
              type="number"
              min={0}
              max={24}
              step={0.25}
              value={draft.defaultHours ?? ''}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  defaultHours: e.target.value === '' ? null : Number(e.target.value),
                })
              }
            />
          </label>
          <label style={{ gridColumn: 'span 5' }}>
            Mode
            <select
              className="control"
              value={draft.generationMode}
              onChange={(e) => setDraft({ ...draft, generationMode: e.target.value })}
            >
              <option value="default">Load by default</option>
              <option value="suggestion">Show as suggestion</option>
            </select>
          </label>

          <label style={{ gridColumn: 'span 4' }}>
            Project
            <LookupSelect
              label="Select project"
              value={projectOf(draft)}
              options={lookups.projects}
              onSelect={(project) =>
                setDraft({
                  ...draft,
                  projectId: project.id,
                  projectName: project.name,
                  redmineIssueId: null,
                  issueSubject: null,
                })
              }
            />
          </label>
          <label style={{ gridColumn: 'span 8' }}>
            Issue
            <IssuePicker
              value={issueOf(draft)}
              projectId={draft.projectId ?? null}
              onSelect={(issue) =>
                setDraft({
                  ...draft,
                  redmineIssueId: issue?.id ?? null,
                  issueSubject: issue?.subject ?? null,
                  projectId: issue?.projectId ?? draft.projectId,
                  projectName: issue?.projectName ?? draft.projectName,
                })
              }
            />
          </label>

          <label style={{ gridColumn: 'span 4' }}>
            Activity type
            <LookupSelect
              label="Select activity"
              value={activityOf(draft)}
              options={lookups.activities}
              onSelect={(activity) =>
                setDraft({
                  ...draft,
                  activityId: activity.id,
                  activityName: activity.name,
                })
              }
            />
          </label>
          <label style={{ gridColumn: 'span 8' }}>
            Default description
            <input
              className="control"
              value={draft.defaultDescription ?? ''}
              onChange={(e) =>
                setDraft({ ...draft, defaultDescription: e.target.value || null })
              }
            />
          </label>
        </div>

        <div className="row wrap">
          {DAYS.map(([value, label]) => (
            <label key={value} className="row">
              <input
                type="checkbox"
                checked={draft.applicableDays.includes(value)}
                onChange={(e) => {
                  const days = e.target.checked
                    ? [...draft.applicableDays, value]
                    : draft.applicableDays.filter((d) => d !== value);
                  setDraft({ ...draft, applicableDays: days });
                }}
              />
              {label}
            </label>
          ))}
        </div>

        <div className="row wrap">
          <button
            className="btn primary"
            disabled={busy || !draft.name.trim()}
            onClick={() => void save()}
          >
            {draft.id ? 'Update template' : 'Save template'}
          </button>
          {draft.id > 0 && (
            <button className="btn" onClick={() => setDraft(emptyTemplate())}>
              Cancel edit
            </button>
          )}
        </div>
      </section>

      <section className="panel stack">
        <h2>Templates</h2>
        {templates.length === 0 && <p className="muted">No templates yet.</p>}
        {templates.map((t) => (
          <div
            key={t.id}
            className="row wrap"
            style={{ justifyContent: 'space-between' }}
          >
            <div>
              <strong>{t.name}</strong> <span className="badge">{t.generationMode}</span>{' '}
              <span className="muted">
                {t.defaultHours ?? '—'}h · {t.applicableDays.join(', ')}
              </span>
              <div className="muted">
                {t.projectName ?? 'No project'}
                {' · '}
                {issueOf(t) ? issueLabel(issueOf(t)!) : 'No issue'}
                {t.activityName ? ` · ${t.activityName}` : ''}
              </div>
              {t.defaultDescription && (
                <div className="muted">{t.defaultDescription}</div>
              )}
            </div>
            <div className="row">
              <button className="btn" onClick={() => setDraft(t)}>
                Edit
              </button>
              <button className="btn" onClick={() => void remove(t.id)}>
                Delete
              </button>
            </div>
          </div>
        ))}
      </section>

      {snapshot && templates.length > 0 && (
        <section className="panel stack">
          <h2>Weekly description override</h2>
          <p className="muted">
            Applies to the chosen template for the open week. Daily overrides still win.
          </p>
          <div className="manual-grid">
            <label style={{ gridColumn: 'span 4' }}>
              Template
              <select
                className="control"
                value={overrideTemplateId ?? ''}
                onChange={(e) => setOverrideTemplateId(Number(e.target.value))}
              >
                {templates.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.name}
                  </option>
                ))}
              </select>
            </label>
            <label style={{ gridColumn: 'span 8' }}>
              Description
              <input
                className="control"
                value={weeklyOverride}
                onChange={(e) => setWeeklyOverride(e.target.value)}
                placeholder="Override description for this week"
              />
            </label>
          </div>
          <div>
            <button
              className="btn"
              disabled={!weeklyOverride.trim()}
              onClick={() => void saveOverride()}
            >
              Save override
            </button>
          </div>
        </section>
      )}

      {message && <p className="success">{message}</p>}
      {error && <p className="error">{error}</p>}
    </div>
  );
}
