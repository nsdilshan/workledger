import { useEffect, useState } from 'react';
import { api } from '@/services/tauriApi';
import { formatDay, formatHours, formatWeek, weekdayLabel } from '@/lib/dates';
import { countOf, errorText } from '@/lib/entries';
import type { WeekSnapshot, WorklogPreview } from '@/types';

interface Source {
  name: string;
  bytes: number[];
}

interface Props {
  snapshot: WeekSnapshot;
  onChange: (snap: WeekSnapshot) => void;
  text: string;
  onText: (text: string) => void;
}

export function WorklogImport({ snapshot, onChange, text, onText }: Props) {
  const { id: timesheetId, weekStart } = snapshot.timesheet;
  const [source, setSource] = useState<Source | null>(null);
  const [preview, setPreview] = useState<WorklogPreview | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  // The preview depends on the open week, so it follows the week picker.
  useEffect(() => {
    setPreview(null);
    setMessage(null);
    if (!source) return;
    let cancelled = false;
    setError(null);
    api
      .previewWorklog(timesheetId, source.name, source.bytes)
      .then((result) => {
        if (!cancelled) setPreview(result);
      })
      .catch((e) => {
        if (!cancelled) setError(errorText(e));
      });
    return () => {
      cancelled = true;
    };
  }, [source, timesheetId]);

  async function pickFile(extensions: string[]) {
    setError(null);
    try {
      const picked = await api.pickWorklogFile(extensions);
      if (!picked) return;
      if (!extensions.some((ext) => picked.name.toLowerCase().endsWith(ext))) {
        setSource(null);
        setError(
          `${picked.name} is not supported here. Choose a ${extensions.join(' or ')} file.`,
        );
        return;
      }
      setSource(picked);
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function runImport() {
    if (!source) return;
    setBusy(true);
    setError(null);
    setMessage(null);
    try {
      const result = await api.importWorklog(timesheetId, source.name, source.bytes);
      onChange(await api.getWeek(timesheetId));
      const parts: string[] = [];
      if (result.createdEntryIds.length) {
        parts.push(
          `Imported ${countOf(result.createdEntryIds.length, 'draft entry', 'draft entries')}`,
        );
      }
      if (result.updatedEntryIds.length) {
        parts.push(
          `updated ${countOf(result.updatedEntryIds.length, 'recurring entry', 'recurring entries')}`,
        );
      }
      if (result.matchedIssues) {
        parts.push(
          `matched ${countOf(result.matchedIssues, 'Redmine issue', 'Redmine issues')}`,
        );
      }
      if (result.skippedDuplicates) {
        parts.push(`${result.skippedDuplicates} already imported`);
      }
      if (result.unresolvedCount) {
        parts.push(`${result.unresolvedCount} to fix in the Week tab`);
      }
      setMessage(parts.length ? `${parts.join('; ')}.` : 'Nothing new to import.');
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  async function downloadTemplate() {
    setError(null);
    try {
      const path = await api.exportWorklogTemplate(timesheetId);
      if (path) setMessage(`Template saved to ${path}`);
    } catch (e) {
      setError(errorText(e));
    }
  }

  const incomplete = preview?.thisWeek.filter((l) => !l.parseOk).length ?? 0;

  return (
    <>
      <section className="panel stack">
        <h2>Upload a work log</h2>
        <div className="row wrap">
          <button
            className="btn primary"
            onClick={() => void pickFile(['.txt'])}
          >
            Upload TXT…
          </button>
          <button
            className="btn primary"
            onClick={() => void pickFile(['.csv', '.xlsx'])}
          >
            Upload CSV / Excel…
          </button>
          <button className="btn" onClick={() => void downloadTemplate()}>
            Download TXT template…
          </button>
        </div>
        <p className="muted">
          A file can cover a whole month. Only lines dated in the open week are imported.
          CSV and Excel need <code>date</code> and <code>hours</code> columns;{' '}
          <code>reference</code> and <code>description</code> are optional.
        </p>
      </section>

      <section className="panel stack">
        <h2>Or paste text</h2>
        <textarea
          className="control"
          style={{ height: 'auto', padding: '0.6rem' }}
          rows={7}
          aria-label="Work log text"
          placeholder={`WEEK: ${weekStart}\n\nMONDAY\n- JIRA-123 | What you did | 2h\n- PR review | 1h`}
          value={text}
          onChange={(e) => onText(e.target.value)}
        />
        <div>
          <button
            className="btn"
            disabled={!text.trim()}
            onClick={() =>
              setSource({
                name: 'pasted-text.txt',
                bytes: Array.from(new TextEncoder().encode(text)),
              })
            }
          >
            Check text
          </button>
        </div>
      </section>

      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}

      {source && preview && (
        <section className="panel stack">
          <div className="page-head">
            <h2>
              {source.name}: {countOf(preview.thisWeek.length, 'entry', 'entries')} for{' '}
              {formatWeek(weekStart)}
            </h2>
            <button
              className="btn primary"
              disabled={busy || preview.thisWeek.length === 0}
              onClick={() => void runImport()}
            >
              Import {preview.thisWeek.length} into this week
            </button>
          </div>
          {message && <p className="success">{message}</p>}

          {preview.otherWeeks.length > 0 && (
            <div className="row wrap">
              <span className="muted">Also in this file:</span>
              {preview.otherWeeks.map((week) => (
                <button
                  key={week.weekStart}
                  className="link"
                  onClick={() =>
                    void api
                      .openWeek(week.weekStart)
                      .then(onChange)
                      .catch((e) => setError(errorText(e)))
                  }
                >
                  {formatWeek(week.weekStart)} ({week.count})
                </button>
              ))}
            </div>
          )}

          {preview.problems.length > 0 && (
            <div className="stack">
              <strong className="error">
                Can't import {countOf(preview.problems.length, 'line', 'lines')}. Fix the
                file and upload it again.
              </strong>
              {preview.problems.map((line) => (
                <div key={line.lineNumber}>
                  <span className="badge warn">Line {line.lineNumber}</span>{' '}
                  <code>{line.raw.trim()}</code>{' '}
                  <span className="error">{line.error}</span>
                </div>
              ))}
            </div>
          )}

          {incomplete > 0 && (
            <p className="muted">
              {countOf(incomplete, 'line', 'lines')} marked below will be imported as
              unresolved, to fix in the Week tab.
            </p>
          )}

          {preview.thisWeek.length > 0 && (
            <table className="entry-table">
              <colgroup>
                <col style={{ width: '7.5rem' }} />
                <col style={{ width: '9rem' }} />
                <col />
                <col style={{ width: '5rem' }} />
              </colgroup>
              <thead>
                <tr>
                  <th>Day</th>
                  <th>Reference</th>
                  <th>Description</th>
                  <th>Time</th>
                </tr>
              </thead>
              <tbody>
                {preview.thisWeek.map((line) => (
                  <tr key={line.lineNumber}>
                    <td>
                      {line.entryDate &&
                        `${weekdayLabel(line.entryDate)} ${formatDay(line.entryDate)}`}
                    </td>
                    <td>{line.jiraReference}</td>
                    <td>
                      {line.description}
                      {line.error && (
                        <div className="error">
                          Line {line.lineNumber}: {line.error}
                        </div>
                      )}
                    </td>
                    <td>{formatHours(line.hours)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </section>
      )}
      {message && !preview && <p className="success">{message}</p>}
    </>
  );
}
