import { invoke } from '@tauri-apps/api/core';
import type {
  ActivityTemplate,
  AiSuggestionRequest,
  AiSuggestionResult,
  AppSettings,
  CalendarImportResult,
  ConnectionSettings,
  ConnectionTestResult,
  EntryUpdate,
  FavouriteIssue,
  ManualEntryInput,
  MatchResult,
  RecentIssue,
  RedmineActivity,
  RedmineIssue,
  RedmineProject,
  SubmissionPreview,
  SubmissionResult,
  TimesheetEntry,
  WeekSnapshot,
  WeeklyReport,
  WeeklyTimesheet,
  WorklogImportResult,
  WorklogPreview,
} from '@/types';

export const api = {
  getSettings: () => invoke<AppSettings>('get_settings'),
  saveSettings: (settings: AppSettings) => invoke<void>('save_settings', { settings }),
  getConnection: () => invoke<ConnectionSettings | null>('get_connection'),
  saveConnection: (args: {
    name: string;
    baseUrl: string;
    apiKey: string;
    commentMaxLength?: number;
  }) => invoke<ConnectionSettings>('save_connection', args),
  hasRedmineApiKey: () => invoke<boolean>('has_redmine_api_key'),
  testRedmineConnection: (baseUrl?: string, apiKey?: string) =>
    invoke<ConnectionTestResult>('test_redmine_connection', { baseUrl, apiKey }),
  listProjects: () => invoke<RedmineProject[]>('list_projects'),
  searchIssues: (projectId: number | null, query: string) =>
    invoke<RedmineIssue[]>('search_issues', { projectId, query }),
  listActivities: () => invoke<RedmineActivity[]>('list_activities'),
  openWeek: (date: string) => invoke<WeekSnapshot>('open_week', { date }),
  getWeek: (timesheetId: number) => invoke<WeekSnapshot>('get_week', { timesheetId }),
  listWeeks: () => invoke<WeeklyTimesheet[]>('list_weeks'),
  refreshWeek: (timesheetId: number) =>
    invoke<WeekSnapshot>('refresh_week', { timesheetId }),
  setDayType: (timesheetId: number, dayDate: string, dayType: string, note?: string) =>
    invoke<WeekSnapshot>('set_day_type', { timesheetId, dayDate, dayType, note }),
  addManualEntry: (input: ManualEntryInput) =>
    invoke<TimesheetEntry>('add_manual_entry', { input }),
  updateEntry: (entryId: number, update: EntryUpdate) =>
    invoke<TimesheetEntry>('update_entry', { entryId, update }),
  deleteEntry: (entryId: number) => invoke<void>('delete_entry', { entryId }),
  clearDrafts: (timesheetId: number, dayDate: string | null) =>
    invoke<WeekSnapshot>('clear_drafts', { timesheetId, dayDate }),
  acceptSuggestion: (entryId: number) =>
    invoke<TimesheetEntry>('accept_suggestion', { entryId }),
  approveEntries: (entryIds: number[]) => invoke<void>('approve_entries', { entryIds }),
  listTemplates: () => invoke<ActivityTemplate[]>('list_templates'),
  saveTemplate: (template: ActivityTemplate) =>
    invoke<ActivityTemplate>('save_template', { template }),
  deleteTemplate: (templateId: number) => invoke<void>('delete_template', { templateId }),
  generateRecurring: (timesheetId: number) =>
    invoke<WeekSnapshot>('generate_recurring', { timesheetId }),
  saveWeekOverride: (overrideRow: {
    id: number;
    timesheetId: number;
    templateId: number;
    scope: string;
    dayDate?: string | null;
    description?: string | null;
  }) => invoke<void>('save_week_override', { overrideRow }),
  previewWorklog: (timesheetId: number, fileName: string, bytes: number[]) =>
    invoke<WorklogPreview>('preview_worklog', { timesheetId, fileName, bytes }),
  importWorklog: (timesheetId: number, fileName: string, bytes: number[]) =>
    invoke<WorklogImportResult>('import_worklog', { timesheetId, fileName, bytes }),
  pickWorklogFile: (extensions: string[]) =>
    invoke<{ name: string; bytes: number[] } | null>('pick_worklog_file', { extensions }),
  exportWorklogTemplate: (timesheetId: number) =>
    invoke<string | null>('export_worklog_template', { timesheetId }),
  matchEntryIssue: (entryId: number) =>
    invoke<MatchResult>('match_entry_issue', { entryId }),
  matchAllIssues: (timesheetId: number) =>
    invoke<MatchResult[]>('match_all_issues', { timesheetId }),
  listFavourites: () => invoke<FavouriteIssue[]>('list_favourites'),
  addFavourite: (fav: FavouriteIssue) => invoke<void>('add_favourite', { fav }),
  removeFavourite: (id: number) => invoke<void>('remove_favourite', { id }),
  listRecentIssues: () => invoke<RecentIssue[]>('list_recent_issues'),
  previewSubmission: (timesheetId: number) =>
    invoke<SubmissionPreview>('preview_submission', { timesheetId }),
  submitTimesheet: (timesheetId: number, dryRun: boolean) =>
    invoke<SubmissionResult>('submit_timesheet', { timesheetId, dryRun }),
  resolveUnknownEntry: (entryId: number) =>
    invoke<TimesheetEntry>('resolve_unknown_entry', { entryId }),
  getWeeklyReport: (timesheetId: number) =>
    invoke<WeeklyReport>('get_weekly_report', { timesheetId }),
  importInbox: (timesheetId: number) =>
    invoke<WeekSnapshot>('import_inbox', { timesheetId }),
  getInboxPath: () => invoke<string>('get_inbox_path'),
  importIcs: (timesheetId: number, content: string) =>
    invoke<CalendarImportResult>('import_ics', { timesheetId, content }),
  startOutlookLogin: () => invoke<[string, string, string]>('start_outlook_login'),
  completeOutlookLogin: (deviceCode: string) =>
    invoke<boolean>('complete_outlook_login', { deviceCode }),
  hasOutlookToken: () => invoke<boolean>('has_outlook_token'),
  importOutlook: (timesheetId: number) =>
    invoke<CalendarImportResult>('import_outlook', { timesheetId }),
  saveAiApiKey: (apiKey: string) => invoke<void>('save_ai_api_key', { apiKey }),
  hasAiApiKey: () => invoke<boolean>('has_ai_api_key'),
  previewAiPrompt: (req: AiSuggestionRequest) =>
    invoke<string>('preview_ai_prompt', { req }),
  requestAiSuggestion: (req: AiSuggestionRequest) =>
    invoke<AiSuggestionResult>('request_ai_suggestion', { req }),
  parseHoursInput: (input: string) =>
    invoke<number | null>('parse_hours_input', { input }),
  appDataDir: () => invoke<string>('app_data_dir'),
};
