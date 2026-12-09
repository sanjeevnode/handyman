import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import * as browser from '@/lib/browser';
import { inApp } from '@/lib/tauri';
import type { ActivityRow, Kept, Recipe, RunResult, RunRow, TaskPlan, TaskView, UndoAnswer } from '@/lib/types';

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
  shortcuts: {
    /** Pauses the keyboard shortcuts while new keys are recorded, or brings them back. */
    pause: (paused: boolean) => call<null>('shortcuts_pause', { paused }),
  },
  /** Whether the first-run setup is done. */
  setupDone: () => call<boolean>('setup_state'),
  /** Finishes the first-run setup, turning on the tasks picked. */
  finishSetup: (turnOn: number[]) => call<null>('setup_finish', { turnOn }),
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

/** Turns whatever a command threw into a sentence. */
export function errorText(error: unknown): string {
  if (typeof error === 'string') return error;
  if (error instanceof Error) return error.message;
  return String(error);
}
