import { useEffect, useRef, useState } from 'react';
import { CalendarDays, ChevronLeft, ChevronRight } from 'lucide-react';
import {
  addDays,
  addMonths,
  formatMonth,
  formatWeek,
  monthWeeks,
  todayIso,
  weekStartOf,
} from '@/lib/dates';

const WEEKDAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];

interface Props {
  weekStart: string;
  /** Called with any date inside the chosen week. */
  onPick: (date: string) => void;
}

export function WeekPicker({ weekStart, onPick }: Props) {
  const ref = useRef<HTMLDivElement>(null);
  const [month, setMonth] = useState<string | null>(null);
  const open = month !== null;
  const today = todayIso();

  useEffect(() => {
    if (!open) return;
    const onPointer = (e: PointerEvent) => {
      if (e.target instanceof Node && !ref.current?.contains(e.target)) setMonth(null);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setMonth(null);
    };
    window.addEventListener('pointerdown', onPointer);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('pointerdown', onPointer);
      window.removeEventListener('keydown', onKey);
    };
  }, [open]);

  function pick(date: string) {
    setMonth(null);
    onPick(date);
  }

  return (
    <div className="week-picker" ref={ref}>
      <button className="btn" onClick={() => pick(addDays(weekStart, -7))}>
        Previous
      </button>
      <button
        className="btn week-picker-current"
        aria-haspopup="dialog"
        aria-expanded={open}
        // Mid-week decides the month when a week spans two.
        onClick={() => setMonth(open ? null : addDays(weekStart, 3))}
      >
        <CalendarDays size={16} aria-hidden />
        {formatWeek(weekStart)}
      </button>
      <button className="btn" onClick={() => pick(addDays(weekStart, 7))}>
        Next
      </button>
      <button
        className="btn"
        disabled={weekStart === weekStartOf(today)}
        onClick={() => pick(today)}
      >
        This week
      </button>

      {month && (
        <div className="week-popover" role="dialog" aria-label="Choose a week">
          <div className="row week-popover-head">
            <button
              className="btn icon"
              aria-label="Previous month"
              onClick={() => setMonth(addMonths(month, -1))}
            >
              <ChevronLeft size={16} />
            </button>
            <strong>{formatMonth(month)}</strong>
            <button
              className="btn icon"
              aria-label="Next month"
              onClick={() => setMonth(addMonths(month, 1))}
            >
              <ChevronRight size={16} />
            </button>
          </div>
          <div className="week-popover-row muted">
            {WEEKDAYS.map((d) => (
              <span key={d}>{d}</span>
            ))}
          </div>
          {monthWeeks(month).map((week) => (
            <button
              key={week.start}
              className={`week-popover-row week ${week.start === weekStart ? 'active' : ''}`}
              aria-label={formatWeek(week.start)}
              onClick={() => pick(week.start)}
            >
              {week.days.map((day) => (
                <span
                  key={day}
                  className={`${day.slice(0, 7) === month.slice(0, 7) ? '' : 'outside'} ${
                    day === today ? 'today' : ''
                  }`}
                >
                  {Number(day.slice(8))}
                </span>
              ))}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
