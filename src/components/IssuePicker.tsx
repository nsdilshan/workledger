import { useEffect, useRef, useState, type KeyboardEvent } from 'react';
import { createPortal } from 'react-dom';
import { api } from '@/services/tauriApi';
import { errorText, issueLabel, type Named } from '@/lib/entries';
import type { RedmineIssue } from '@/types';

interface Props {
  value: Named | null;
  projectId: number | null;
  onSelect: (issue: RedmineIssue | null) => void;
  placeholder?: string;
}

/** One box that shows the chosen issue and searches Redmine as you type. */
export function IssuePicker({
  value,
  projectId,
  onSelect,
  placeholder = 'Search issue by #id, JIRA ref or title',
}: Props) {
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  // null means the list is closed and the box shows the chosen issue.
  const [query, setQuery] = useState<string | null>(null);
  const [results, setResults] = useState<RedmineIssue[]>([]);
  const [message, setMessage] = useState<string | null>(null);
  const [active, setActive] = useState(0);
  const open = query !== null;
  const label = value ? issueLabel(value) : '';

  useEffect(() => {
    if (query === null) return;
    let cancelled = false;
    setMessage('Searching…');
    const timer = setTimeout(() => {
      api
        .searchIssues(projectId, query)
        .then((found) => {
          if (cancelled) return;
          setResults(found);
          setActive(0);
          setMessage(found.length ? null : 'No matching issues');
        })
        .catch((e) => {
          if (cancelled) return;
          setResults([]);
          setMessage(errorText(e));
        });
    }, 250);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [query, projectId]);

  useEffect(() => {
    if (!open) return;
    // The list is positioned once, so close it when the page moves under it.
    const close = (e: Event) => {
      if (e.target instanceof Node && listRef.current?.contains(e.target)) return;
      setQuery(null);
    };
    window.addEventListener('scroll', close, true);
    window.addEventListener('resize', close);
    return () => {
      window.removeEventListener('scroll', close, true);
      window.removeEventListener('resize', close);
    };
  }, [open]);

  function choose(issue: RedmineIssue | null) {
    onSelect(issue);
    setQuery(null);
  }

  function onKeyDown(e: KeyboardEvent) {
    if (!open) {
      if (e.key === 'ArrowDown') setQuery('');
      return;
    }
    if (e.key === 'ArrowDown') setActive((i) => Math.min(i + 1, results.length - 1));
    else if (e.key === 'ArrowUp') setActive((i) => Math.max(i - 1, 0));
    else if (e.key === 'Enter') {
      if (!message && results[active]) choose(results[active]);
    } else if (e.key === 'Escape') setQuery(null);
    else return;
    // Keep Enter and Escape from saving or cancelling the surrounding row.
    e.preventDefault();
    e.stopPropagation();
  }

  function renderList() {
    const box = inputRef.current?.getBoundingClientRect();
    if (!box) return null;
    const width = Math.max(box.width, 380);
    const above = box.bottom + 280 > window.innerHeight && box.top > 280;
    return createPortal(
      <div
        ref={listRef}
        className="picker-list"
        role="listbox"
        style={{
          left: Math.max(8, Math.min(box.left, window.innerWidth - width - 8)),
          width,
          ...(above
            ? { bottom: window.innerHeight - box.top + 4 }
            : { top: box.bottom + 4 }),
        }}
        // Keep focus in the input so blur does not close the list first.
        onMouseDown={(e) => e.preventDefault()}
      >
        {value && (
          <button
            type="button"
            className="picker-option muted"
            onClick={() => choose(null)}
          >
            Remove issue
          </button>
        )}
        {message ? (
          <div className="picker-option muted">{message}</div>
        ) : (
          results.map((issue, i) => (
            <button
              key={issue.id}
              type="button"
              role="option"
              aria-selected={i === active}
              className={`picker-option ${i === active ? 'active' : ''}`}
              onClick={() => choose(issue)}
            >
              <span>{issueLabel({ id: issue.id, name: issue.subject })}</span>
              <span className="muted">
                {[issue.trackerName, issue.projectName].filter(Boolean).join(' · ')}
              </span>
            </button>
          ))
        )}
      </div>,
      document.body,
    );
  }

  return (
    <>
      <input
        ref={inputRef}
        className="control"
        role="combobox"
        aria-label="Issue"
        aria-expanded={open}
        title={label || undefined}
        placeholder={open && label ? label : placeholder}
        value={query ?? label}
        onFocus={() => setQuery('')}
        onClick={() => setQuery((q) => q ?? '')}
        onChange={(e) => setQuery(e.target.value)}
        onBlur={() => setQuery(null)}
        onKeyDown={onKeyDown}
      />
      {open && renderList()}
    </>
  );
}
