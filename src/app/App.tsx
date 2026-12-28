import { useEffect, useState } from 'react';
import { WeekView } from '@/features/week/WeekView';
import { ImportView } from '@/features/import/ImportView';
import { RecurringView } from '@/features/recurring/RecurringView';
import { SettingsView } from '@/features/settings/SettingsView';
import { api } from '@/services/tauriApi';
import { todayIso } from '@/lib/dates';
import type { ViewId, WeekSnapshot } from '@/types';

const NAV: Array<{ id: ViewId; label: string }> = [
  { id: 'week', label: 'Week' },
  { id: 'import', label: 'Import' },
  { id: 'recurring', label: 'Recurring' },
  { id: 'settings', label: 'Settings' },
];

export default function App() {
  const [view, setView] = useState<ViewId>('week');
  const [snapshot, setSnapshot] = useState<WeekSnapshot | null>(null);
  const [bootError, setBootError] = useState<string | null>(null);

  useEffect(() => {
    void (async () => {
      try {
        const snap = await api.openWeek(todayIso());
        setSnapshot(snap);
      } catch (e) {
        setBootError(String(e));
      }
    })();
  }, []);

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">WorkLedger</div>
        <nav className="stack" style={{ gap: '0.35rem' }}>
          {NAV.map((item) => (
            <button
              key={item.id}
              className={`nav-btn ${view === item.id ? 'active' : ''}`}
              onClick={() => setView(item.id)}
            >
              {item.label}
            </button>
          ))}
        </nav>
        {snapshot && (
          <div className="muted" style={{ marginTop: 'auto', fontSize: '0.8rem' }}>
            Week of {snapshot.timesheet.weekStart}
            <br />
            {snapshot.totalHours.toFixed(2)}h · {snapshot.unresolved.length} unresolved
          </div>
        )}
      </aside>
      <main className="main">
        {bootError && <p className="error">{bootError}</p>}
        {view === 'week' && <WeekView snapshot={snapshot} onChange={setSnapshot} />}
        {view === 'import' && <ImportView snapshot={snapshot} onChange={setSnapshot} />}
        {view === 'recurring' && (
          <RecurringView snapshot={snapshot} onChange={setSnapshot} />
        )}
        {view === 'settings' && <SettingsView />}
      </main>
    </div>
  );
}
