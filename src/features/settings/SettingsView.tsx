import { useEffect, useState } from 'react';
import { api } from '@/services/tauriApi';
import { useRedmineLookups } from '@/lib/redmine';
import type { AppSettings, ConnectionSettings } from '@/types';

export function SettingsView() {
  const lookups = useRedmineLookups();
  const [connection, setConnection] = useState<ConnectionSettings | null>(null);
  const [name, setName] = useState('Default');
  const [baseUrl, setBaseUrl] = useState('');
  const [apiKey, setApiKey] = useState('');
  const [commentMax, setCommentMax] = useState(255);
  const [hasKey, setHasKey] = useState(false);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [aiKey, setAiKey] = useState('');
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [testing, setTesting] = useState(false);
  const [inboxPath, setInboxPath] = useState('');
  const [hasOutlook, setHasOutlook] = useState(false);
  const [hasAi, setHasAi] = useState(false);

  useEffect(() => {
    void (async () => {
      const [conn, s, key, inbox, outlook, ai] = await Promise.all([
        api.getConnection(),
        api.getSettings(),
        api.hasRedmineApiKey(),
        api.getInboxPath(),
        api.hasOutlookToken(),
        api.hasAiApiKey(),
      ]);
      setConnection(conn);
      if (conn) {
        setName(conn.name);
        setBaseUrl(conn.baseUrl);
        setCommentMax(conn.commentMaxLength);
      }
      setSettings(s);
      setHasKey(key);
      setInboxPath(inbox);
      setHasOutlook(outlook);
      setHasAi(ai);
    })();
  }, []);

  async function saveConn() {
    setError(null);
    setMessage(null);
    try {
      const saved = await api.saveConnection({
        name,
        baseUrl,
        apiKey,
        commentMaxLength: commentMax,
      });
      setConnection(saved);
      setHasKey(await api.hasRedmineApiKey());
      setApiKey('');
      setMessage('Connection saved. API key stored in the OS keychain.');
    } catch (e) {
      setError(String(e));
    }
  }

  async function testConn() {
    setTesting(true);
    setError(null);
    setMessage(null);
    try {
      const result = await api.testRedmineConnection(
        baseUrl || undefined,
        apiKey || undefined,
      );
      if (result.ok) {
        setMessage(`Connected as ${result.userName ?? result.userLogin ?? 'user'}`);
      } else {
        setError(result.error ?? 'Connection failed');
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setTesting(false);
    }
  }

  async function saveAppSettings() {
    if (!settings) return;
    setError(null);
    try {
      await api.saveSettings(settings);
      if (aiKey.trim()) {
        await api.saveAiApiKey(aiKey);
        setAiKey('');
        setHasAi(true);
      }
      setInboxPath(await api.getInboxPath());
      setMessage('Settings saved.');
    } catch (e) {
      setError(String(e));
    }
  }

  async function startOutlook() {
    setError(null);
    try {
      const [userCode, deviceCode, uri] = await api.startOutlookLogin();
      setMessage(`Open ${uri} and enter code ${userCode}. Waiting for approval…`);
      const timer = window.setInterval(async () => {
        try {
          const done = await api.completeOutlookLogin(deviceCode);
          if (done) {
            window.clearInterval(timer);
            setHasOutlook(true);
            setMessage('Outlook connected.');
          }
        } catch (e) {
          window.clearInterval(timer);
          setError(String(e));
        }
      }, 3000);
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <div className="stack">
      <div>
        <h1 style={{ margin: 0, fontFamily: 'Georgia, serif' }}>Settings</h1>
        <p className="muted">Redmine connection, calendar, inbox and optional AI.</p>
      </div>

      <section className="panel stack">
        <h2 style={{ margin: 0 }}>Redmine</h2>
        <div className="row wrap">
          <div className="field">
            <label>Name</label>
            <input value={name} onChange={(e) => setName(e.target.value)} />
          </div>
          <div className="field">
            <label>Base URL</label>
            <input
              placeholder="https://redmine.example.com"
              value={baseUrl}
              onChange={(e) => setBaseUrl(e.target.value)}
            />
          </div>
        </div>
        <div className="row wrap">
          <div className="field">
            <label>API key {hasKey ? '(saved)' : ''}</label>
            <input
              type="password"
              placeholder={hasKey ? '•••••••• (leave blank to keep)' : 'Paste API key'}
              value={apiKey}
              onChange={(e) => setApiKey(e.target.value)}
            />
          </div>
          <div className="field" style={{ maxWidth: 160 }}>
            <label>Comment max length</label>
            <input
              type="number"
              value={commentMax}
              onChange={(e) => setCommentMax(Number(e.target.value))}
            />
          </div>
        </div>
        <div className="row">
          <button className="btn primary" onClick={() => void saveConn()}>
            Save connection
          </button>
          <button className="btn" disabled={testing} onClick={() => void testConn()}>
            {testing ? 'Testing…' : 'Test connection'}
          </button>
          {connection && <span className="badge green">#{connection.id}</span>}
        </div>
      </section>

      {settings && (
        <section className="panel stack">
          <h2 style={{ margin: 0 }}>App</h2>
          <div className="row wrap">
            <div className="field">
              <label>Default project</label>
              <select
                className="control"
                aria-label="Default project"
                value={settings.defaultProjectId ?? ''}
                onChange={(e) => {
                  const project = lookups.projects.find(
                    (p) => String(p.id) === e.target.value,
                  );
                  setSettings({
                    ...settings,
                    defaultProjectId: project ? project.id : null,
                    defaultProjectName: project ? project.name : null,
                  });
                }}
              >
                <option value="">None</option>
                {settings.defaultProjectId != null &&
                  !lookups.projects.some((p) => p.id === settings.defaultProjectId) && (
                    <option value={settings.defaultProjectId}>
                      {settings.defaultProjectName ?? `Project ${settings.defaultProjectId}`}
                    </option>
                  )}
                {lookups.projects.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                  </option>
                ))}
              </select>
            </div>
            <div className="field">
              <label>Default activity</label>
              <select
                className="control"
                aria-label="Default activity"
                value={settings.defaultActivityId ?? ''}
                onChange={(e) => {
                  const activity = lookups.activities.find(
                    (a) => String(a.id) === e.target.value,
                  );
                  setSettings({
                    ...settings,
                    defaultActivityId: activity ? activity.id : null,
                    defaultActivityName: activity ? activity.name : null,
                  });
                }}
              >
                <option value="">None</option>
                {settings.defaultActivityId != null &&
                  !lookups.activities.some((a) => a.id === settings.defaultActivityId) && (
                    <option value={settings.defaultActivityId}>
                      {settings.defaultActivityName ??
                        `Activity ${settings.defaultActivityId}`}
                    </option>
                  )}
                {lookups.activities.map((a) => (
                  <option key={a.id} value={a.id}>
                    {a.name}
                  </option>
                ))}
              </select>
            </div>
          </div>
          <div className="row wrap">
            <div className="field">
              <label>Inbox folder</label>
              <input
                value={settings.inboxPath ?? ''}
                placeholder={inboxPath}
                onChange={(e) =>
                  setSettings({ ...settings, inboxPath: e.target.value || null })
                }
              />
            </div>
            <div className="field">
              <label>Outlook client ID</label>
              <input
                value={settings.outlookClientId ?? ''}
                onChange={(e) =>
                  setSettings({ ...settings, outlookClientId: e.target.value || null })
                }
              />
            </div>
          </div>
          <div className="row">
            <label className="row">
              <input
                type="checkbox"
                checked={settings.aiEnabled}
                onChange={(e) => setSettings({ ...settings, aiEnabled: e.target.checked })}
              />
              Enable AI suggestions
            </label>
            {hasOutlook ? (
              <span className="badge green">Outlook connected</span>
            ) : (
              <button className="btn" onClick={() => void startOutlook()}>
                Connect Outlook
              </button>
            )}
          </div>
          <div className="row wrap">
            <div className="field">
              <label>AI base URL</label>
              <input
                value={settings.aiBaseUrl}
                onChange={(e) => setSettings({ ...settings, aiBaseUrl: e.target.value })}
              />
            </div>
            <div className="field">
              <label>AI model</label>
              <input
                value={settings.aiModel}
                onChange={(e) => setSettings({ ...settings, aiModel: e.target.value })}
              />
            </div>
            <div className="field">
              <label>AI API key {hasAi ? '(saved)' : ''}</label>
              <input
                type="password"
                value={aiKey}
                onChange={(e) => setAiKey(e.target.value)}
                placeholder={hasAi ? '••••••••' : 'Optional'}
              />
            </div>
          </div>
          <button className="btn primary" onClick={() => void saveAppSettings()}>
            Save settings
          </button>
          <p className="muted">Inbox path: {inboxPath}</p>
        </section>
      )}

      {message && <p className="success">{message}</p>}
      {error && <p className="error">{error}</p>}
    </div>
  );
}
