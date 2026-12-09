import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import * as browser from '@/lib/browser';
import type { Route } from '@/lib/nav';
import { inApp } from '@/lib/tauri';
import type { ActivityRow, Kept, Recipe, RunResult, RunRow, TaskPlan, TaskView } from '@/lib/types';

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
  totals: () => call<{ freedThisMonth: number }>('activity_totals'),
  /** The never-touch list: folders and files Handyman never deletes or moves. */
  shortcuts: {
    /** Pauses the keyboard shortcuts while new keys are recorded, or brings them back. */
    pause: (paused: boolean) => call<null>('shortcuts_pause', { paused }),
  },
  /** A screen a keyboard shortcut asked the window to show, such as a task's preview. */
  takeScreen: () => call<Route | null>('take_screen'),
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

/** Calls `callback` when a keyboard shortcut wants a screen shown. Returns a function that stops it. */
export function onOpenScreen(callback: () => void): () => void {
  if (!inApp) return () => {};
  const stop = listen('open-screen', () => callback());
  return () => void stop.then((unlisten) => unlisten());
}

/** Turns whatever a command threw into a sentence. */
export function errorText(error: unknown): string {
  if (typeof error === 'string') return error;
  if (error instanceof Error) return error.message;
  return String(error);
}
