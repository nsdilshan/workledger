import { useState } from 'react';
import { api } from '@/services/tauriApi';
import { WeekPicker } from '@/components/WeekPicker';
import { errorText } from '@/lib/entries';
import type { WeekSnapshot } from '@/types';
import { WorklogImport } from './WorklogImport';

interface Props {
  snapshot: WeekSnapshot | null;
  onChange: (snap: WeekSnapshot) => void;
}

export function ImportView({ snapshot, onChange }: Props) {
  const [text, setText] = useState('');
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [aiPreview, setAiPreview] = useState<string | null>(null);
  const [aiSuggestion, setAiSuggestion] = useState<string | null>(null);

  if (!snapshot) {
    return <p className="muted">Open a week first.</p>;
  }
  const timesheetId = snapshot.timesheet.id;

  /** Run an import, reload the week, and show the message it returns. */
  async function run(action: () => Promise<string>) {
    setError(null);
    setMessage(null);
    try {
      const done = await action();
      onChange(await api.getWeek(timesheetId));
      setMessage(done);
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function askAi() {
    setError(null);
    const request = {
      kind: 'parse_worklog',
      text,
      context: 'Help structure this work log. Do not invent hours.',
    };
    try {
      setAiPreview(await api.previewAiPrompt(request));
      setAiSuggestion((await api.requestAiSuggestion(request)).suggestion);
    } catch (e) {
      setError(errorText(e));
    }
  }

  return (
    <div className="stack">
      <div className="page-head">
        <div>
          <h1 className="page-title">Import</h1>
          <p className="muted">
            Work logs, inbox drops, and calendar meetings feed the same week.
          </p>
        </div>
        <WeekPicker
          weekStart={snapshot.timesheet.weekStart}
          onPick={(date) =>
            void api
              .openWeek(date)
              .then(onChange)
              .catch((e) => setError(errorText(e)))
          }
        />
      </div>

      <WorklogImport
        snapshot={snapshot}
        onChange={onChange}
        text={text}
        onText={setText}
      />

      <section className="panel stack">
        <h2>After importing</h2>
        <div className="row wrap">
          <button
            className="btn"
            onClick={() =>
              void run(async () => {
                const matches = await api.matchAllIssues(timesheetId);
                return `Matched ${matches.filter((m) => m.issue).length} / ${matches.length} references`;
              })
            }
          >
            Match JIRA references
          </button>
          <button className="btn" disabled={!text.trim()} onClick={() => void askAi()}>
            AI interpret pasted text (optional)
          </button>
        </div>
      </section>

      <section className="panel stack">
        <h2>Inbox & calendar</h2>
        <div className="row wrap">
          <button
            className="btn"
            onClick={() =>
              void run(async () => {
                await api.importInbox(timesheetId);
                return 'Inbox imported.';
              })
            }
          >
            Import inbox JSON
          </button>
          <label className="btn">
            Import ICS
            <input
              type="file"
              accept=".ics"
              hidden
              onChange={(e) => {
                const file = e.target.files?.[0];
                e.target.value = '';
                if (!file) return;
                void run(async () => {
                  const res = await api.importIcs(timesheetId, await file.text());
                  return `Calendar: ${res.suggestions.length} suggestions, ${res.ignored.length} ignored, ${res.overlaps.length} overlaps`;
                });
              }}
            />
          </label>
          <button
            className="btn"
            onClick={() =>
              void run(async () => {
                const res = await api.importOutlook(timesheetId);
                return `Outlook: ${res.suggestions.length} suggestions`;
              })
            }
          >
            Import Outlook week
          </button>
        </div>
      </section>

      {aiPreview && (
        <section className="panel stack">
          <h2>AI prompt preview</h2>
          <pre style={{ whiteSpace: 'pre-wrap', fontSize: '0.85rem' }}>{aiPreview}</pre>
          {aiSuggestion && (
            <>
              <h2>Suggestion</h2>
              <pre style={{ whiteSpace: 'pre-wrap' }}>{aiSuggestion}</pre>
            </>
          )}
        </section>
      )}

      {message && <p className="success">{message}</p>}
      {error && <p className="error">{error}</p>}
    </div>
  );
}
