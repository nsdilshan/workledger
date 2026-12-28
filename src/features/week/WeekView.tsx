import { useMemo, useRef, useState } from 'react';
import { RefreshCw, Repeat, Trash2, Upload, X } from 'lucide-react';
import { api } from '@/services/tauriApi';
import { ConfirmDialog } from '@/components/ConfirmDialog';
import { WeekPicker } from '@/components/WeekPicker';
import { formatDay, formatHours, todayIso, weekdayLabel } from '@/lib/dates';
import {
  countOf,
  entryTitle,
  errorText,
  isApplied,
  isApprovable,
  isReadyToSubmit,
  isSuggestion,
} from '@/lib/entries';
import { useRedmineLookups } from '@/lib/redmine';
import type {
  SubmissionResult,
  TimesheetEntry,
  WeekSnapshot,
  WeeklyReport,
} from '@/types';
import { WeekGrid } from '@/features/submit/WeekGrid';
import { EntryTable } from './EntryTable';

interface Props {
  snapshot: WeekSnapshot | null;
  onChange: (snap: WeekSnapshot) => void;
}

interface EntryGroup {
  key: string;
  status: string;
  label: string;
  detail: string | null;
  errorMessage: string | null;
  entries: TimesheetEntry[];
}
function isUnsentDraft(entry: TimesheetEntry): boolean {
  return entry.status === 'draft' && !entry.redmineTimeEntryId;
}

/** One group per issue and status, with drafts first. */
function groupEntries(entries: TimesheetEntry[]): EntryGroup[] {
  const map = new Map<string, EntryGroup>();
  for (const e of entries) {
    const title = entryTitle(e);
    const desc = e.description?.trim() || null;
    const label = title !== 'No issue' ? title : (desc ?? title);
    const detail = desc && desc !== label ? desc : null;
    const key = JSON.stringify([
      e.status,
      e.projectId ?? null,
      e.redmineIssueId ?? null,
      e.jiraReference ?? null,
      e.activityId ?? null,
      label,
      detail,
    ]);
    const group = map.get(key) ?? {
      key,
      status: e.status,
      label,
      detail,
      errorMessage: e.errorMessage ?? null,
      entries: [],
    };
    map.set(key, group);
    group.entries.push(e);
  }
  const order = (g: EntryGroup) => (g.status === 'draft' ? 0 : 1);
  return Array.from(map.values()).sort(
    (a, b) => order(a) - order(b) || a.label.localeCompare(b.label),
  );
}
export function WeekView({ snapshot, onChange }: Props) {
  const lookups = useRedmineLookups();
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const dayPanelRef = useRef<HTMLElement>(null);
  const [pickedDate, setPickedDate] = useState(todayIso);
  const [editingId, setEditingId] = useState<number | null>(null);
  const [clearing, setClearing] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [importing, setImporting] = useState(false);
  const [result, setResult] = useState<SubmissionResult | null>(null);
  const [report, setReport] = useState<WeeklyReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  // Suggested days picked to apply, and draft days picked to remove.
  const [picked, setPicked] = useState<ReadonlySet<number>>(new Set());
  const [dayOff, setDayOff] = useState<{ date: string; type: string } | null>(null);

  const suggestionGroups = useMemo(
    () => groupEntries((snapshot?.entries ?? []).filter(isSuggestion)),
    [snapshot?.entries],
  );
  const unresolvedGroups = useMemo(
    () => groupEntries(snapshot?.unresolved ?? []),
    [snapshot?.unresolved],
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
        if (opened) onChange(opened);
        else if (snapshot) onChange(await api.getWeek(snapshot.timesheet.id));
      } catch (e) {
        failure ??= e;
      }
      if (failure !== null) setError(errorText(failure));
      return failure === null;
    });
    queue.current = next;
    return next;
  }

  if (!snapshot) {
    return (
      <div className="panel stack">
        <p className="muted">Open a week to start.</p>
        <div>
          <button
            className="btn primary"
            onClick={() => void run(() => api.openWeek(todayIso()))}
          >
            Open this week
          </button>
        </div>
        {error && <p className="error">{error}</p>}
      </div>
    );
  }

  const { timesheet, days } = snapshot;
  const entries = snapshot.entries.filter((e) => !isSuggestion(e));
  const timesheetId = timesheet.id;
  const selectedDay = days.find((d) => d.dayDate === pickedDate) ?? days[0];
  const selectedDate = selectedDay?.dayDate ?? timesheet.weekStart;
  const dayEntries = entries.filter((e) => e.entryDate === selectedDate);
  const strayEntries = entries.filter(
    (e) => !days.some((d) => d.dayDate === e.entryDate),
  );
  const weekDrafts = entries.filter(isUnsentDraft);
  const dayDrafts = dayEntries.filter(isUnsentDraft);
  const approvable = entries.filter(isApprovable);
  const ready = entries.filter(isReadyToSubmit);
  const updates = ready.filter((e) => e.redmineTimeEntryId).length;
  const missingTime = entries.filter((e) => e.hours == null).length;
  const troubled = entries.filter((e) => e.status === 'failed' || e.status === 'unknown');
  const reload = async () => onChange(await api.getWeek(timesheetId));

  function selectDay(date: string) {
    setPickedDate(date);
    setEditingId(null);
  }

  async function refresh() {
    setRefreshing(true);
    await run(() => api.refreshWeek(timesheetId));
    setRefreshing(false);
  }

  async function directImportTxt() {
    setImporting(true);
    await run(async () => {
      const file = await api.pickWorklogFile(['.txt']);
      if (!file) return;
      const check = await api.previewWorklog(timesheetId, file.name, file.bytes);
      if (check.problems.length > 0) {
        const first = check.problems[0];
        throw new Error(
          first
            ? `Validation failed (${countOf(check.problems.length, 'line', 'lines')}): Line ${first.lineNumber}: ${first.error ?? 'Invalid line'}`
            : `Validation failed (${countOf(check.problems.length, 'line', 'lines')})`,
        );
      }
      if (check.thisWeek.length === 0) {
        setMessage(`No entries for this week found in ${file.name}.`);
        return;
      }
      const imported = await api.importWorklog(timesheetId, file.name, file.bytes);
      const parts: string[] = [];
      if (imported.createdEntryIds.length) {
        parts.push(
          `Imported ${countOf(imported.createdEntryIds.length, 'entry', 'entries')}`,
        );
      }
      if (imported.updatedEntryIds.length) {
        parts.push(
          `updated ${countOf(imported.updatedEntryIds.length, 'recurring entry', 'recurring entries')}`,
        );
      }
      if (imported.matchedIssues) {
        parts.push(
          `matched ${countOf(imported.matchedIssues, 'Redmine issue', 'Redmine issues')}`,
        );
      }
      if (imported.skippedDuplicates) {
        parts.push(`${imported.skippedDuplicates} already imported`);
      }
      setMessage(parts.length ? `${parts.join('; ')}.` : 'Nothing new to import.');
    });
    setImporting(false);
  }

  function clearDrafts(date: string | null) {
    setClearing(false);
    setEditingId(null);
    void run(() => api.clearDrafts(timesheetId, date));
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

  function togglePicked(id: number) {
    setPicked((prev) => {
      const next = new Set(prev);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  }

  function unpick(ids: number[]) {
    setPicked((prev) => new Set([...prev].filter((id) => !ids.includes(id))));
  }

  function applySuggestions(ids: number[]) {
    void run(async () => {
      for (const id of ids) await api.acceptSuggestion(id);
      unpick(ids);
      setMessage(`Added ${countOf(ids.length, 'draft', 'drafts')} to the week.`);
    });
  }

  function removeEntries(ids: number[]) {
    void run(async () => {
      for (const id of ids) await api.deleteEntry(id);
      unpick(ids);
    });
  }

  function unsentWork(date: string): TimesheetEntry[] {
    return entries.filter(
      (e) =>
        e.entryDate === date &&
        !e.redmineTimeEntryId &&
        !['submitting', 'unknown'].includes(e.status),
    );
  }

  function saveDayType(date: string, type: string) {
    setDayOff(null);
    void run(() => api.setDayType(timesheetId, date, type));
  }

  /** Days off lose their unsent entries, so ask first when there are any. */
  function changeDayType(date: string, type: string) {
    if (type !== 'working' && unsentWork(date).length > 0) setDayOff({ date, type });
    else saveDayType(date, type);
  }
  const tableProps = {
    lookups,
    weekStart: timesheet.weekStart,
    weekEnd: timesheet.weekEnd,
    editingId,
    onEdit: setEditingId,
    onSaved: reload,
    onAccept: (id: number) =>
      void run(async () => {
        await api.acceptSuggestion(id);
      }),
    onDelete: (id: number) => void run(() => api.deleteEntry(id)),
  };

  return (
    <div className="stack">
      <div className="page-head">
        <h1 className="page-title">Weekly timesheet</h1>
        <WeekPicker
          weekStart={timesheet.weekStart}
          onPick={(date) => {
            selectDay(date);
            setResult(null);
            setReport(null);
            void run(() => api.openWeek(date));
          }}
        />
      </div>

      <div className="page-head">
        <p className="muted">
          {formatHours(snapshot.totalHours)} total · Nothing reaches Redmine until you
          press Submit.
        </p>
        <div className="row wrap">
          <button
            className="btn primary icon-btn"
            disabled={importing}
            onClick={() => void directImportTxt()}
          >
            <Upload size={15} aria-hidden />
            {importing ? 'Importing…' : 'Import TXT…'}
          </button>
          <button
            className="btn icon-btn"
            disabled={refreshing}
            onClick={() => void refresh()}
          >
            <RefreshCw size={15} aria-hidden />
            {refreshing ? 'Refreshing…' : 'Refresh Redmine'}
          </button>
          <button
            className="btn icon-btn"
            onClick={() => void run(() => api.generateRecurring(timesheetId))}
          >
            <Repeat size={15} aria-hidden />
            Generate recurring
          </button>
          <button
            className="btn icon-btn"
            disabled={weekDrafts.length === 0}
            onClick={() => setClearing(true)}
          >
            <Trash2 size={15} aria-hidden />
            Clear drafts…
          </button>
        </div>
      </div>

      <div className="week-grid">
        {days.map((day) => {
          const total =
            snapshot.totalsByDay.find((t) => t.date === day.dayDate)?.hours ?? 0;
          const working = day.dayType === 'working';
          return (
            <div
              key={day.dayDate}
              className={`day-card ${selectedDate === day.dayDate ? 'active' : ''} ${day.dayType}`}
            >
              <button
                type="button"
                className="day-card-select"
                aria-pressed={selectedDate === day.dayDate}
                onClick={() => selectDay(day.dayDate)}
              >
                <strong>{weekdayLabel(day.dayDate)}</strong>
                <span className="muted">
                  {formatDay(day.dayDate)}
                  {day.dayDate === todayIso() && ' · today'}
                </span>
                <span className="day-card-hours">{formatHours(total)}</span>
              </button>
              <button
                type="button"
                role="switch"
                className="day-switch"
                aria-checked={working}
                aria-label={`${weekdayLabel(day.dayDate)} is a working day`}
                title={working ? 'Working day' : `Not working (${day.dayType})`}
                onClick={() => changeDayType(day.dayDate, working ? 'leave' : 'working')}
              />
            </div>
          );
        })}
      </div>
      <section className="panel stack">
        <WeekGrid
          key={timesheetId}
          snapshot={snapshot}
          lookups={lookups}
          run={run}
          onApprove={(rowEntries) => approve(rowEntries.map((e) => e.id))}
        />
        {missingTime > 0 && (
          <p className="muted">
            {missingTime} without time. These can't be approved yet.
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

        {suggestionGroups.length > 0 && (
          <div className="stack sub-section">
            <h2>Suggestions</h2>
            {suggestionGroups.map((group) => {
              const chosen = group.entries
                .filter((e) => picked.has(e.id) && !isApplied(e, entries))
                .map((e) => e.id);
              return (
                <div key={group.key} className="group-row">
                  <div className="row wrap">
                    <strong>{group.label}</strong>
                    {group.detail && <span className="muted">{group.detail}</span>}
                  </div>
                  <div className="row wrap">
                    {group.entries.map((e) => {
                      const applied = isApplied(e, entries);
                      return (
                        <button
                          key={e.id}
                          type="button"
                          className={`date-toggle ${picked.has(e.id) && !applied ? 'active' : ''}`}
                          aria-pressed={applied || picked.has(e.id)}
                          disabled={applied}
                          title={applied ? 'Already in the week' : undefined}
                          onClick={() => togglePicked(e.id)}
                        >
                          {weekdayLabel(e.entryDate)} {formatDay(e.entryDate)}
                        </button>
                      );
                    })}
                    <button
                      className="btn primary"
                      disabled={chosen.length === 0}
                      onClick={() => applySuggestions(chosen)}
                    >
                      Apply
                    </button>
                    <button
                      className="btn icon"
                      aria-label={`Dismiss suggestion ${group.label}`}
                      title="Dismiss suggestion"
                      onClick={() => removeEntries(group.entries.map((e) => e.id))}
                    >
                      <X size={15} />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )}

        {unresolvedGroups.length > 0 && (
          <div className="stack sub-section">
            <h2>Unresolved</h2>
            {unresolvedGroups.map((group) => {
              const removing = group.entries
                .filter((e) => isUnsentDraft(e) && picked.has(e.id))
                .map((e) => e.id);
              return (
                <div key={group.key} className="group-row">
                  <div className="row wrap">
                    <span className="badge warn">{group.status}</span>
                    <strong>{group.label}</strong>
                    {group.errorMessage && (
                      <span className="error">{group.errorMessage}</span>
                    )}
                  </div>
                  <div className="row wrap">
                    {group.entries.map((e) => (
                      <button
                        key={e.id}
                        type="button"
                        className={`date-toggle ${picked.has(e.id) ? '' : 'active'}`}
                        aria-pressed={!picked.has(e.id)}
                        disabled={!isUnsentDraft(e)}
                        onClick={() => togglePicked(e.id)}
                      >
                        {weekdayLabel(e.entryDate)} {formatDay(e.entryDate)}
                      </button>
                    ))}
                    {removing.length > 0 && (
                      <button
                        className="btn danger"
                        onClick={() => removeEntries(removing)}
                      >
                        Remove {countOf(removing.length, 'day', 'days')}
                      </button>
                    )}
                    <button
                      className="btn"
                      onClick={() => {
                        const first = group.entries[0];
                        if (!first) return;
                        setPickedDate(first.entryDate);
                        setEditingId(first.id);
                        dayPanelRef.current?.scrollIntoView({ behavior: 'smooth' });
                      }}
                    >
                      Fix
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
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

      <section ref={dayPanelRef} className="panel stack">
        <div className="page-head">
          <h2>
            {weekdayLabel(selectedDate)} {formatDay(selectedDate, true)}
          </h2>
          <div className="row">
            {(['working', 'leave', 'holiday'] as const).map((type) => (
              <button
                key={type}
                className={`btn ${selectedDay?.dayType === type ? 'primary' : ''}`}
                aria-pressed={selectedDay?.dayType === type}
                onClick={() => changeDayType(selectedDate, type)}
              >
                {type.charAt(0).toUpperCase() + type.slice(1)}
              </button>
            ))}
          </div>
        </div>
        {dayEntries.length === 0 ? (
          <p className="muted">No entries for this day.</p>
        ) : (
          <EntryTable {...tableProps} entries={dayEntries} />
        )}
      </section>

      {strayEntries.length > 0 && (
        <section className="panel stack">
          <h2>Dated outside this week</h2>
          <p className="muted">Edit the date to move these into the week.</p>
          <EntryTable {...tableProps} entries={strayEntries} />
        </section>
      )}

      {clearing && (
        <ConfirmDialog
          title="Clear draft entries?"
          onCancel={() => setClearing(false)}
          actions={[
            {
              label: `Clear ${weekdayLabel(selectedDate)} (${dayDrafts.length})`,
              onClick: () => clearDrafts(selectedDate),
              danger: true,
              disabled: dayDrafts.length === 0,
            },
            {
              label: `Clear whole week (${weekDrafts.length})`,
              onClick: () => clearDrafts(null),
              danger: true,
            },
          ]}
        >
          This permanently deletes drafts in WorkLedger. Approved entries, suggestions and
          anything already in Redmine are kept.
        </ConfirmDialog>
      )}

      {dayOff && (
        <ConfirmDialog
          title={`Mark ${weekdayLabel(dayOff.date)} as ${dayOff.type}?`}
          onCancel={() => setDayOff(null)}
          actions={[
            {
              label: 'Clear the day',
              danger: true,
              onClick: () => saveDayType(dayOff.date, dayOff.type),
            },
          ]}
        >
          This permanently deletes{' '}
          {countOf(unsentWork(dayOff.date).length, 'unsent entry', 'unsent entries')} from{' '}
          {formatDay(dayOff.date)}. Time already in Redmine is kept.
        </ConfirmDialog>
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
