export interface ConnectionSettings {
  id: number;
  name: string;
  baseUrl: string;
  commentMaxLength: number;
  isDefault: boolean;
}

export interface AppSettings {
  theme: string;
  weekStartsOn: string;
  aiEnabled: boolean;
  aiBaseUrl: string;
  aiModel: string;
  inboxPath: string | null;
  outlookClientId: string | null;
  calendarIgnoreKeywords: string[];
  calendarConsolidateKeywords: string[];
  defaultProjectId: number | null;
  defaultProjectName: string | null;
  defaultActivityId: number | null;
  defaultActivityName: string | null;
}

export interface RedmineProject {
  id: number;
  name: string;
  identifier: string;
}

export interface RedmineIssue {
  id: number;
  projectId: number;
  projectName: string;
  subject: string;
  trackerName?: string | null;
  statusName?: string | null;
}

export interface RedmineActivity {
  id: number;
  name: string;
  isDefault: boolean;
}

export interface ConnectionTestResult {
  ok: boolean;
  userName?: string | null;
  userLogin?: string | null;
  error?: string | null;
}

export interface WeeklyTimesheet {
  id: number;
  weekStart: string;
  weekEnd: string;
  status: string;
  connectionId?: number | null;
}

export interface TimesheetDay {
  id: number;
  timesheetId: number;
  dayDate: string;
  dayType: string;
  note?: string | null;
}

export interface TimesheetEntry {
  id: number;
  timesheetId: number;
  entryDate: string;
  projectId?: number | null;
  projectName?: string | null;
  redmineIssueId?: number | null;
  issueSubject?: string | null;
  jiraReference?: string | null;
  activityId?: number | null;
  activityName?: string | null;
  hours?: number | null;
  description?: string | null;
  sourceType: string;
  status: string;
  redmineTimeEntryId?: number | null;
  redmineUpdatedOn?: string | null;
  errorMessage?: string | null;
  fingerprint?: string | null;
  proposedIssueSubject?: string | null;
}

export interface EntryUpdate {
  entryDate?: string | null;
  projectId?: number | null;
  projectName?: string | null;
  redmineIssueId?: number | null;
  issueSubject?: string | null;
  jiraReference?: string | null;
  activityId?: number | null;
  activityName?: string | null;
  hours?: number | null;
  clearHours?: boolean;
  clearIssue?: boolean;
  description?: string | null;
  proposedIssueSubject?: string | null;
}

export interface ManualEntryInput {
  timesheetId: number;
  entryDate: string;
  projectId?: number | null;
  projectName?: string | null;
  redmineIssueId?: number | null;
  issueSubject?: string | null;
  jiraReference?: string | null;
  activityId?: number | null;
  activityName?: string | null;
  hours?: number | null;
  description?: string | null;
}

export interface ActivityTemplate {
  id: number;
  name: string;
  defaultHours?: number | null;
  defaultDescription?: string | null;
  generationMode: string;
  applicableDays: string[];
  projectId?: number | null;
  projectName?: string | null;
  redmineIssueId?: number | null;
  issueSubject?: string | null;
  activityId?: number | null;
  activityName?: string | null;
  isActive: boolean;
}

export interface DaySummary {
  date: string;
  hours: number;
  dayType: string;
}

export interface WeekSnapshot {
  timesheet: WeeklyTimesheet;
  days: TimesheetDay[];
  entries: TimesheetEntry[];
  unresolved: TimesheetEntry[];
  totalsByDay: DaySummary[];
  totalHours: number;
}

export interface WorklogLine {
  lineNumber: number;
  raw: string;
  day?: string | null;
  entryDate?: string | null;
  jiraReference?: string | null;
  description?: string | null;
  hours?: number | null;
  parseOk: boolean;
  error?: string | null;
}

export interface WorklogImportResult {
  weekStart?: string | null;
  lines: WorklogLine[];
  createdEntryIds: number[];
  updatedEntryIds: number[];
  matchedIssues: number;
  skippedDuplicates: number;
  unresolvedCount: number;
  outsideWeek: number;
}

export interface WorklogPreview {
  thisWeek: WorklogLine[];
  problems: WorklogLine[];
  otherWeeks: Array<{ weekStart: string; count: number }>;
}

export interface MatchResult {
  jiraReference: string;
  status: string;
  issue?: RedmineIssue | null;
  candidates: RedmineIssue[];
}

export interface FavouriteIssue {
  id: number;
  connectionId: number;
  projectId: number;
  projectName: string;
  redmineIssueId: number;
  issueSubject: string;
  jiraReference?: string | null;
}

export interface RecentIssue {
  projectId: number;
  projectName: string;
  redmineIssueId: number;
  issueSubject: string;
  jiraReference?: string | null;
  lastUsedAt: string;
}

export interface SubmissionPreview {
  items: Array<{
    entryId: number;
    action: string;
    payload: unknown;
    warnings: string[];
  }>;
  issueProposals: Array<{
    entryId: number;
    projectId: number;
    subject: string;
    description?: string | null;
  }>;
}

export interface SubmissionResult {
  submitted: number;
  failed: number;
  unknown: number;
  createdIssues: number;
  results: Array<{
    entryId: number;
    status: string;
    redmineTimeEntryId?: number | null;
    error?: string | null;
  }>;
}

export interface WeeklyReport {
  weekStart: string;
  weekEnd: string;
  totalHours: number;
  submittedHours: number;
  draftHours: number;
  byDay: DaySummary[];
  byProject: Array<{
    projectId?: number | null;
    projectName: string;
    hours: number;
  }>;
}

export interface CalendarImportResult {
  events: Array<{
    id: string;
    title: string;
    start: string;
    end: string;
    description?: string | null;
    isCancelled: boolean;
    durationHours: number;
  }>;
  suggestions: TimesheetEntry[];
  overlaps: string[];
  ignored: string[];
}

export interface AiSuggestionRequest {
  kind: string;
  text: string;
  context?: string | null;
}

export interface AiSuggestionResult {
  suggestion: string;
  previewPrompt: string;
}

export type ViewId = 'week' | 'import' | 'recurring' | 'settings';
