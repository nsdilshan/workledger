import { useRef, useState } from 'react';
import { api } from '@/services/tauriApi';
import { ConfirmDialog } from '@/components/ConfirmDialog';
import { WeekPicker } from '@/components/WeekPicker';
import { formatDay, formatHours, weekdayLabel } from '@/lib/dates';
import {
  countOf,
  entryTitle,
  errorText,
  isApprovable,
  isReadyToSubmit,
} from '@/lib/entries';
import { useRedmineLookups } from '@/lib/redmine';
import type {
  SubmissionPreview,
  SubmissionResult,
  WeekSnapshot,
  WeeklyReport,
} from '@/types';
import { WeekGrid } from './WeekGrid';

interface Props {
  snapshot: WeekSnapshot | null;
  onChange: (snap: WeekSnapshot) => void;
}

export function SubmitView({ snapshot, onChange }: Props) {
  const lookups = useRedmineLookups();
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const [preview, setPreview] = useState<SubmissionPreview | null>(null);
  const [result, setResult] = useState<SubmissionResult | null>(null);
  const [report, setReport] = useState<WeeklyReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);

  if (!snapshot) {
    return <p className="muted">Open a week first.</p>;
  }

  const timesheetId = snapshot.timesheet.id;
  const approvable = snapshot.entries.filter(isApprovable);
  const ready = snapshot.entries.filter(isReadyToSubmit);
  const updates = ready.filter((e) => e.redmineTimeEntryId).length;
  const missingTime = snapshot.entries.filter((e) => e.hours == null).length;
  const suggestions = snapshot.entries.filter((e) => e.status === 'suggested').length;
  const troubled = snapshot.entries.filter(
    (e) => e.status === 'failed' || e.status === 'unknown',
  );

  /**
   * Actions run one after another. Leaving a cell and clicking Approve happen
   * together, and approving has to see the saved value.
   */
  function run(action: () => Promise<WeekSnapshot | void>): Promise<boolean> {
    const next = queue.current.then(async () => {
      setError(null);
      setMessage(null);
      let failure: unknown = null;
      let opened: WeekSnapshot | void = undefined;
      try {
        opened = await action();
      } catch (e) {
        failure = e;
      }
      try {
        // Reload after a failure too: some of the changes may have been saved.
        onChange(opened ?? (await api.getWeek(timesheetId)));
      } catch (e) {
        failure ??= e;
      }
      if (failure !== null) setError(errorText(failure));
      return failure === null;
    });
    queue.current = next;
    return next;
  }

  function approve(ids?: number[]) {
    void run(async () => {
      const latest = await api.getWeek(timesheetId);
      const targets = latest.entries.filter(
        (e) => isApprovable(e) && (!ids || ids.includes(e.id)),
      );
      await api.approveEntries(targets.map((e) => e.id));
      setMessage(`Approved ${countOf(targets.length, 'entry', 'entries')}.`);
    });
  }

  function submit(dryRun: boolean) {
    setConfirming(false);
    setBusy(true);
    void run(async () => {
      const res = await api.submitTimesheet(timesheetId, dryRun);
      setResult(res);
      setMessage(
        dryRun
          ? 'Dry run complete — nothing was written to Redmine.'
          : `Submitted ${res.submitted}, failed ${res.failed}, unknown ${res.unknown}.`,
      );
    }).finally(() => setBusy(false));
  }

  return (
    <div className="stack">
      <div className="page-head">
        <div>
          <h1 className="page-title">Review & submit</h1>
          <p className="muted">Nothing reaches Redmine until you press Submit.</p>
        </div>
        <WeekPicker
          weekStart={snapshot.timesheet.weekStart}
          onPick={(date) => {
            setPreview(null);
            setResult(null);
            setReport(null);
            void run(() => api.openWeek(date));
          }}
        />
      </div>

      <section className="panel stack">
        <WeekGrid
          key={timesheetId}
          snapshot={snapshot}
          lookups={lookups}
          run={run}
          onApprove={(entries) => approve(entries.map((e) => e.id))}
        />
        {(missingTime > 0 || suggestions > 0) && (
          <p className="muted">
            {[
              missingTime > 0 && `${missingTime} without time`,
              suggestions > 0 &&
                `${countOf(suggestions, 'suggestion', 'suggestions')} to accept in the Week tab`,
            ]
              .filter(Boolean)
              .join(' · ')}
            . These can't be approved yet.
          </p>
        )}
        <div className="row wrap">
          <button className="btn" onClick={() => approve()} disabled={!approvable.length}>
            Approve all ({approvable.length})
          </button>
          <button
            className="btn primary"
            disabled={busy || ready.length === 0}
            onClick={() => setConfirming(true)}
          >
            Submit to Redmine ({ready.length})
          </button>
          <button
            className="btn"
            onClick={() =>
              void run(async () => setPreview(await api.previewSubmission(timesheetId)))
            }
          >
            Dry-run preview
          </button>
          <button className="btn" disabled={busy} onClick={() => submit(true)}>
            Run dry-run submit
          </button>
          <button
            className="btn"
            onClick={() =>
              void run(async () => setReport(await api.getWeeklyReport(timesheetId)))
            }
          >
            Weekly report
          </button>
        </div>
        {message && <p className="success">{message}</p>}
        {error && (
          <p className="error" role="alert">
            {error}
          </p>
        )}
      </section>

      {troubled.length > 0 && (
        <section className="panel stack">
          <h2>Problems from the last submit</h2>
          {troubled.map((e) => (
            <div key={e.id} className="row wrap">
              <span className="badge danger">{e.status}</span>
              <span>
                {weekdayLabel(e.entryDate)} {formatDay(e.entryDate)} ·{' '}
                {formatHours(e.hours)} · {entryTitle(e)}
              </span>
              {e.errorMessage && <span className="error">{e.errorMessage}</span>}
              {e.status === 'unknown' && (
                <button
                  className="btn"
                  onClick={() =>
                    void run(async () => {
                      await api.resolveUnknownEntry(e.id);
                    })
                  }
                >
                  Resolve unknown
                </button>
              )}
            </div>
          ))}
        </section>
      )}

      {preview && (
        <section className="panel stack">
          <h2>Preview payloads</h2>
          {preview.issueProposals.length > 0 && (
            <div className="stack">
              <strong>Issue proposals</strong>
              {preview.issueProposals.map((p) => (
                <div key={p.entryId}>
                  Entry {p.entryId}: create “{p.subject}” in project {p.projectId}
                </div>
              ))}
            </div>
          )}
          {preview.items.map((item) => (
            <div key={item.entryId} className="stack">
              <div className="row">
                <span className="badge">{item.action}</span>
                <span>Entry #{item.entryId}</span>
                {item.warnings.map((w) => (
                  <span key={w} className="badge warn">
                    {w}
                  </span>
                ))}
              </div>
              <pre style={{ margin: 0, whiteSpace: 'pre-wrap', fontSize: '0.8rem' }}>
                {JSON.stringify(item.payload, null, 2)}
              </pre>
            </div>
          ))}
        </section>
      )}

      {result && (
        <section className="panel stack">
          <h2>Submission result</h2>
          {result.results.map((r) => (
            <div key={r.entryId} className="row wrap">
              <span className={`badge ${r.status === 'submitted' ? 'green' : 'warn'}`}>
                {r.status}
              </span>
              <span>Entry #{r.entryId}</span>
              {r.redmineTimeEntryId && <span>#{r.redmineTimeEntryId}</span>}
              {r.error && <span className="error">{r.error}</span>}
            </div>
          ))}
        </section>
      )}

      {report && (
        <section className="panel stack">
          <h2>Weekly report</h2>
          <p>
            Total {formatHours(report.totalHours)} · Submitted{' '}
            {formatHours(report.submittedHours)} · Draft {formatHours(report.draftHours)}
          </p>
          <div className="row wrap">
            {report.byDay.map((d) => (
              <span key={d.date} className="badge">
                {d.date.slice(5)} {formatHours(d.hours)}
              </span>
            ))}
          </div>
          <div className="stack">
            {report.byProject.map((p) => (
              <div key={`${p.projectId}-${p.projectName}`}>
                {p.projectName}: {formatHours(p.hours)}
              </div>
            ))}
          </div>
        </section>
      )}

      {confirming && (
        <ConfirmDialog
          title={`Submit ${countOf(ready.length, 'entry', 'entries')} to Redmine?`}
          onCancel={() => setConfirming(false)}
          actions={[{ label: 'Submit', onClick: () => submit(false) }]}
        >
          New: {ready.length - updates}. Changes to entries already in Redmine: {updates}.
          {approvable.length > 0 && ` Not approved, so not sent: ${approvable.length}.`}
        </ConfirmDialog>
      )}
    </div>
  );
}
