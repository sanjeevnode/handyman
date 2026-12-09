import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import * as browser from '@/lib/browser';
import { inApp } from '@/lib/tauri';
import type {
  ActivityRow,
  AppLists,
  BackupSaved,
  BackupView,
  GeneralSettings,
  IconPlace,
  IconsView,
  ImportView,
  Asking,
  Kept,
  MemoryView,
  OwnFiles,
  PauseView,
  QuickItem,
  Recipe,
  Restored,
  RunResult,
  RunRow,
  ShortcutView,
  SshKey,
  SshOverview,
  SshServer,
  SshServerForm,
  SshTest,
  StuckAnswer,
  TaskPlan,
  TaskView,
  Ticks,
  UndoAnswer,
  UpdateState,
  UpdateView,
} from '@/lib/types';

export type DriveSpace = { drive: string; totalBytes: number; freeBytes: number };

/** Calls the background part, or the stand-in when the screens are opened in a plain browser. */
function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return inApp ? invoke<T>(command, args) : browser.call<T>(command, args);
}

/** The commands in app/src/tasks.rs. Errors arrive as plain sentences, ready to show. */
export const api = {
  tasks: () => call<TaskView[]>('tasks_list'),
  task: (id: number) => call<TaskView>('task_get', { id }),
  save: (id: number | null, recipe: Recipe) => call<TaskView>('task_save', { id, recipe }),
  remove: (id: number) => call<void>('task_delete', { id }),
  /** A copy of a task, turned off and without its shortcut. */
  duplicate: (id: number) => call<TaskView>('task_duplicate', { id }),
  setEnabled: (id: number, enabled: boolean) => call<TaskView>('task_set_enabled', { id, enabled }),
  /** Runs a task now. With `approve`, acts on the preview just shown, less the items in `keep`. */
  run: (id: number, options: { approve?: { keep: Kept[] }; confirmed?: boolean } = {}) =>
    call<RunResult>('task_run', { id, approve: options.approve ?? null, confirmed: options.confirmed ?? null }),
  preview: (id: number) => call<TaskPlan>('task_preview', { id }),
  waitingPreview: (id: number) => call<TaskPlan | null>('task_waiting_preview', { id }),
  stop: (id: number) => call<boolean>('task_stop', { id }),
  runs: (before?: number, limit?: number) => call<RunRow[]>('runs_list', { before: before ?? null, limit: limit ?? null }),
  activity: (runId: number) => call<ActivityRow[]>('run_activity', { id: runId }),
  /** Puts moved files back and brings things out of the Recycle Bin, by activity line. */
  undo: (ids: number[]) => call<UndoAnswer>('activity_undo', { ids }),
  /** Space freed this month, and in each of the last eight weeks (Monday to Sunday), oldest first. */
  totals: () => call<{ freedThisMonth: number; freedByWeek: number[] }>('activity_totals'),
  /** Values worth offering for one setting of an action, such as the code folders on this PC. */
  suggestions: (kind: string, setting: string) => call<string[]>('step_suggestions', { kind, setting }),
  /** Windows' own picker, for a file or a folder. Null when cancelled. */
  pickPath: (folder: boolean, title: string) => call<string | null>('pick_path', { folder, title }),
  shortcuts: {
    /** Pauses the keyboard shortcuts while new keys are recorded, or brings them back. */
    pause: (paused: boolean) => call<null>('shortcuts_pause', { paused }),
    /** Every shortcut: Handyman's own, then each task's. */
    list: () => call<ShortcutView[]>('shortcuts_list'),
    /** Changes one of Handyman's own shortcuts; null turns it off. */
    set: (id: string, keys: string | null) => call<null>('app_shortcut_set', { id, keys }),
    /** Lets a task's keys run it without the confirmation box, or makes them ask again. */
    setDontAsk: (taskId: number, dontAsk: boolean) => call<null>('shortcut_dont_ask_set', { taskId, dontAsk }),
  },
  /** A task's shortcut icons on the desktop and in the Start menu (app/src/icons.rs). */
  icons: {
    get: (taskId: number) => call<IconsView>('task_icons', { taskId }),
    /** Makes the icon, or deletes it. Happens at once. */
    set: (taskId: number, place: IconPlace, on: boolean) => call<IconsView>('task_icon_set', { taskId, place, on }),
  },
  /** The confirmation box (app/src/confirm.rs). */
  confirm: {
    state: () => call<Asking | null>('confirm_state'),
    yes: (id: number, ticks: Ticks | null) => call<null>('confirm_yes', { id, ticks }),
    no: (id: number) => call<null>('confirm_no', { id }),
    snooze: (id: number) => call<null>('confirm_snooze', { id }),
    stuck: (answer: StuckAnswer) => call<null>('confirm_stuck', { answer }),
    cancel: () => call<null>('confirm_cancel'),
  },
  /** The quick menu: power actions, tasks and Handyman's own. */
  quick: {
    items: () => call<QuickItem[]>('quick_items'),
    run: (id: string) => call<null>('quick_run', { id }),
  },
  /** Power and apps, run on their own: shut down, sleep, close everything and so on. */
  power: {
    /** The power actions offered now, as [kind, name]. Empty when the module is off. */
    list: () => call<[string, string][]>('power_list'),
    run: (kind: string) => call<null>('action_run', { kind }),
  },
  /** The shutdown timer. `set` takes minutes, or a time of day as "21:30"; `at` comes back as RFC 3339. */
  timer: {
    get: () => call<{ at: string } | null>('timer_get'),
    set: (when: { minutes: number } | { at: string }) =>
      call<{ at: string }>('timer_set', { minutes: 'minutes' in when ? when.minutes : null, at: 'at' in when ? when.at : null }),
    cancel: () => call<null>('timer_cancel'),
  },
  /** Pause all tasks. */
  pause: {
    get: () => call<PauseView>('pause_get'),
    set: (how: 'hour' | 'restart' | 'turnedOn' | 'off') => call<PauseView>('pause_set', { how }),
  },
  /** Free up memory. */
  memory: {
    overview: () => call<MemoryView>('memory_overview'),
    close: (apps: string[]) => call<RunResult>('memory_close', { apps }),
  },
  /** Close everything's never-close and also-close lists. */
  appLists: {
    get: () => call<AppLists>('app_lists_get'),
    set: (lists: AppLists) => call<AppLists>('app_lists_set', { lists }),
  },
  general: {
    get: () => call<GeneralSettings>('general_get'),
    set: (settings: GeneralSettings) => call<GeneralSettings>('general_set', { settings }),
  },
  ownFiles: {
    get: () => call<OwnFiles>('own_files_get'),
    set: (choice: OwnFiles) => call<OwnFiles>('own_files_set', { choice }),
  },
  /** The SSH screen (app/src/ssh.rs). */
  ssh: {
    overview: () => call<SshOverview>('ssh_overview'),
    githubCreate: (email: string, passphrase: string) => call<SshKey>('ssh_github_create', { email, passphrase }),
    githubUse: (path: string) => call<SshKey>('ssh_github_use', { path }),
    copyPublicKey: () => call<null>('ssh_copy_public_key'),
    openGithub: () => call<null>('ssh_open_github'),
    /** Tests a server, or GitHub with "github.com". */
    test: (name: string) => call<SshTest>('ssh_test', { name }),
    trust: (name: string, fingerprints: string[]) => call<SshTest>('ssh_trust', { name, fingerprints }),
    save: (server: SshServerForm, original: string | null) => call<SshServer[]>('ssh_server_save', { server, original }),
    remove: (name: string, deleteKey: boolean) => call<SshServer[]>('ssh_server_remove', { name, deleteKey }),
    openTerminal: (name: string) => call<null>('ssh_open_terminal', { name }),
    addToAgent: () => call<null>('ssh_add_to_agent'),
    agentOn: () => call<null>('ssh_agent_on'),
    gitUseWindows: () => call<null>('ssh_git_use_windows'),
    /** Windows' Open box for a PEM file. Null when closed. */
    pickPem: () => call<string | null>('ssh_pick_pem'),
  },
  /** Tasks as files (app/src/files.rs). Each Save or Open box returns null when cancelled. */
  files: {
    /** Saves a task as a recipe file. Returns where. */
    exportTask: (id: number) => call<string | null>('recipe_export', { id }),
    /** Opens a recipe file and shows what it would add. Nothing is saved yet. */
    openTask: () => call<ImportView | null>('recipe_open'),
    /** Adds an imported task, off. Returns its id. */
    importTask: (recipe: Recipe) => call<number>('recipe_import', { recipe }),
    backUp: () => call<BackupSaved | null>('backup_save'),
    /** Opens a backup and works out what restoring it would do. */
    openBackup: () => call<BackupView | null>('backup_open'),
    restore: (path: string, fingerprint: string) => call<Restored>('backup_restore', { path, fingerprint }),
    /** Saves the diagnostics text file for a bug report. Returns where. */
    saveDiagnostics: () => call<string | null>('diagnostics_save'),
  },
  /** Checking for a newer Handyman (app/src/updates.rs). */
  updates: {
    state: () => call<UpdateState>('update_state'),
    check: () => call<UpdateView>('update_check'),
    /** Opens a release's page in the browser. */
    open: (page: string) => call<null>('update_open', { page }),
  },
  /** Whether the first-run setup is done. */
  setupDone: () => call<boolean>('setup_state'),
  /** Finishes the first-run setup: turns on the tasks picked and off the others, and sets the daily update check. */
  finishSetup: (turnOn: number[], turnOff: number[] = [], checkForUpdates: boolean | null = null) =>
    call<null>('setup_finish', { turnOn, turnOff, checkForUpdates }),
  /** The size and free space of the drive Windows is on. Null if it can't be read. */
  driveSpace: () => call<DriveSpace | null>('drive_space'),
  neverTouch: {
    list: () => call<string[]>('never_touch_list'),
    add: (path: string) => call<string[]>('never_touch_add', { path }),
    remove: (path: string) => call<string[]>('never_touch_remove', { path }),
  },
};

/** Calls `callback` whenever a run starts or ends, so open screens can refresh. Returns a function that stops it. */
export function onRunsChanged(callback: () => void): () => void {
  if (!inApp) return browser.subscribe(callback);
  const stop = listen('runs-changed', () => callback());
  return () => void stop.then((unlisten) => unlisten());
}

/**
 * Calls `callback` when the background part says something changed: `confirm-changed`,
 * `timer-changed`, `pause-changed` or `quick-mode` (with the mode). Returns a function that stops it.
 */
export function onEvent<T = null>(name: string, callback: (payload: T) => void): () => void {
  if (!inApp) return browser.subscribe(() => callback(null as T));
  const stop = listen<T>(name, (event) => callback(event.payload));
  return () => void stop.then((unlisten) => unlisten());
}

/** Turns whatever a command threw into a sentence. */
export function errorText(error: unknown): string {
  if (typeof error === 'string') return error;
  if (error instanceof Error) return error.message;
  return String(error);
}
