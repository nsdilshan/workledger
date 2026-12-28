import { useEffect, useState } from 'react';
import { api } from '@/services/tauriApi';
import type { RedmineActivity, RedmineProject } from '@/types';

export interface RedmineLookups {
  projects: RedmineProject[];
  activities: RedmineActivity[];
}

export function useRedmineLookups(): RedmineLookups {
  const [lookups, setLookups] = useState<RedmineLookups>({
    projects: [],
    activities: [],
  });
  useEffect(() => {
    let cancelled = false;
    Promise.all([api.listProjects(), api.listActivities()])
      .then(([projects, activities]) => {
        if (!cancelled) setLookups({ projects, activities });
      })
      .catch(() => {
        // Connection may not be configured yet
      });
    return () => {
      cancelled = true;
    };
  }, []);
  return lookups;
}

/** Reads "2", "1.5", "2h30", "45m" or "2:30". Empty text means no hours yet. */
export async function readHours(input: string): Promise<number | null> {
  if (!input.trim()) return null;
  const hours = await api.parseHoursInput(input);
  if (hours == null || !(hours > 0 && hours <= 24)) {
    throw new Error(`"${input}" is not a valid time. Use 2, 1.5, 2h30, 45m or 2:30.`);
  }
  return hours;
}
