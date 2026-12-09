/*
 * The data the background part sends, mirroring the Rust types in crates/tasks,
 * crates/store, crates/module and crates/engine. Times are UTC strings such as
 * "2026-12-09T09:00:00Z".
 */

export type Weekday = 'mon' | 'tue' | 'wed' | 'thu' | 'fri' | 'sat' | 'sun';
export const WEEKDAYS: Weekday[] = ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun'];

export type Schedule = {
  repeat: 'daily' | 'weekly' | 'monthly';
  days: Weekday[];
  /** 24-hour local time, "21:00". */
  time: string;
  catchUp: boolean;
};

export type Trigger =
  | { type: 'button' }
  | { type: 'startup' }
  | ({ type: 'schedule' } & Schedule)
  | { type: 'newFile'; folder: string }
  /** With dontAsk, a task that shuts down or closes apps runs from its keys without the confirmation box. */
  | { type: 'shortcut'; keys: string; dontAsk?: boolean };

export type Condition =
  | { type: 'pluggedIn' }
  | { type: 'idleFor'; minutes: number }
  | { type: 'freeSpaceBelow'; drive: string; gb: number }
  | { type: 'projectNotChangedFor'; days: number };

/** One thing a task does. `type` names a module's action; the rest are its settings. */
export type Step = { type: string } & Record<string, unknown>;

export type Recipe = {
  format: number;
  name: string;
  enabled: boolean;
  when: Trigger[];
  if: Condition[];
  do: Step[];
  /** Set on the ready-made tasks Handyman makes itself. Their steps are fixed. */
  builtin?: string;
};

export type Outcome = 'done' | 'skipped' | 'failed' | 'stopped';

export type RunRow = {
  id: number;
  taskId: number | null;
  taskName: string | null;
  startedBy: 'button' | 'startup' | 'schedule' | 'newFile' | 'shortcut' | string;
  startedAt: string;
  finishedAt: string | null;
  /** Null while it runs. */
  outcome: Outcome | null;
  freedBytes: number;
  /** The size of everything deleted, recycled or moved. More than freedBytes when files went to the Recycle Bin. */
  changedBytes: number;
  summary: string | null;
};

export type ActivityRow = {
  id: number;
  runId: number;
  at: string;
  /** deleted, recycled, moved, closed, ran, power, skipped or failed. */
  kind: string;
  path: string | null;
  detail: string | null;
  bytes: number | null;
  /** For a move or a Recycle Bin delete: until when it can be undone, and when it was. */
  undo?: { expiresAt: string; undoneAt: string | null };
};

/** How an undo went. `sentence` is one line to show. */
export type UndoAnswer = { putBack: number; problems: string[]; sentence: string };

export type TaskView = {
  id: number;
  name: string;
  enabled: boolean;
  recipe: Recipe | null;
  /** Why it can't run as it is, such as a module that's turned off. */
  problem: string | null;
  /** Why a run is waiting for the user to check it, such as being much bigger than usual. */
  waiting: string | null;
  lastRun: RunRow | null;
  nextRun: string | null;
  /** Queued or running. */
  busy: boolean;
  createdAt: string;
  updatedAt: string;
};

export type Change = 'deleteForever' | 'toRecycleBin' | 'move' | 'closeApp' | 'runCommand' | 'power';

/** An item unticked in a preview, to leave as it is. */
export type Kept = { path: string; modified: string | null };

export type PlanItem = {
  change: Change;
  path: string | null;
  to: string | null;
  group: string;
  bytes: number;
  modified: string | null;
  detail: string | null;
};

export type SkippedItem = { path: string | null; why: string };

export type PlannedStep = {
  step: Step;
  name: string;
  guard: 'none' | 'preview' | 'confirm';
  items: PlanItem[];
  skipped: SkippedItem[];
  /** Something to know before saying yes, such as a folder being in OneDrive. */
  warning?: string;
};

export type TaskPlan = {
  taskId: number | null;
  taskName: string;
  madeAt: string;
  steps: PlannedStep[];
  /** Why an approved task waits anyway: the run is much bigger than usual. */
  warning?: string;
};

export type RunResult =
  | { result: 'recorded'; run: RunRow }
  | { result: 'needsPreview'; plan: TaskPlan; run: RunRow | null }
  | { result: 'needsConfirm'; plan: TaskPlan }
  /** A new file started it and there was nothing to do yet. Never the answer to a button. */
  | { result: 'quiet' };

/** The two ticks for shut down, restart and sign out. */
export type Ticks = { cleanUpFirst: boolean; closeEverythingFirst: boolean };

/** Where the confirmation box is. Times are RFC 3339. */
export type ConfirmStage =
  | { stage: 'ask' }
  /** Counting down to `endsAt`; none while it waits because the PC is in use. */
  | { stage: 'countdown'; endsAt: string | null }
  | { stage: 'working'; progress: string }
  /** Apps that didn't close, by name. */
  | { stage: 'stuck'; apps: string[] }
  | { stage: 'lastChance'; what: string; endsAt: string };

/** What the confirmation box shows (app/src/confirm.rs). */
export type Asking = {
  id: number;
  title: string;
  taskName: string;
  kind: string;
  startedBy: string;
  ticks: Ticks | null;
  steps: string[];
  closing: string[];
} & ConfirmStage;

export type StuckAnswer = 'wait' | 'forceClose' | 'cancel' | 'leave';

/** One line of the quick menu. */
export type QuickItem = { id: string; label: string; group: string; keys: string | null; detail: string | null };

/** Whether tasks are paused: for an hour, until restart, or until turned back on. */
export type PauseView = { how: 'hour' | 'restart' | 'turnedOn' | null; until: string | null };

/** A keyboard shortcut as Settings lists it. App shortcuts have `usual`; task ones `taskId`. */
export type ShortcutView = {
  id: string;
  name: string;
  keys: string | null;
  usual: string | null;
  taskId: number | null;
  on: boolean;
  /** For a task that asks before it runs: whether its keys run it without asking. Null otherwise. */
  dontAsk: boolean | null;
  problem: string | null;
};

/** Where a task's shortcut icon can go. */
export type IconPlace = 'desktop' | 'startMenu';

/** Where a task's shortcut icons are. */
export type IconsView = { desktop: boolean; startMenu: boolean };

/** What Close everything never closes, and what else it closes. Program names, lowercase. */
export type AppLists = { neverClose: string[]; alsoClose: string[] };

/** Settings for the app as a whole. `activityDays` null keeps every run. */
export type GeneralSettings = { activityDays: number | null; quiet: boolean; checkForUpdates: boolean };

/** A recipe file opened to import: the task as it would be added (off), and what changed on the way in. */
export type ImportView = { path: string; file: string; recipe: Recipe; notes: string[] };

/** Where a backup went and what it holds. `unreadable` tasks couldn't be read, so aren't in it. */
export type BackupSaved = { path: string; tasks: number; settings: number; unreadable: number };

/** What restoring a backup would do. A restore replaces every task and setting. */
export type RestorePlan = {
  madeWith: string;
  madeAt: string;
  tasks: { name: string; enabled: boolean; note: string | null }[];
  leftOut: string[];
  settings: number;
  tasksNow: number;
};

/** A backup opened to restore. The fingerprint tells whether the file changes before the restore. */
export type BackupView = { path: string; fingerprint: string; plan: RestorePlan };

/** What a restore did, and where what it replaced was saved first. */
export type Restored = { tasks: number; keptAt: string };

export type Release = { version: string; page: string; publishedAt: string | null };
export type UpdateView = { current: string; latest: Release; newer: boolean; checkedAt: string };
export type UpdateState = { current: string; lastChecked: string | null };

/** What happens to the user's own files (screenshots, Downloads) when a task clears them. */
export type OwnFiles = 'recycleBin' | 'deleteForever';

export type MemoryApp = { name: string; exe: string; bytes: number; processes: number; open: boolean; kept: boolean };
export type MemoryView = { total: number; used: number; apps: MemoryApp[] };

/** Windows' SSH agent service. */
export type SshAgent = 'running' | 'stopped' | 'disabled' | 'missing';

/** A key as the SSH screen shows it. Never the private key. */
export type SshKey = { path: string; publicKey: string; fingerprint: string; art: string };

/** A server Handyman added to the SSH config. */
export type SshServer = { name: string; hostName: string; user: string; port: number; identityFile: string; keyFound: boolean };

export type SshOverview = {
  tools: { openssh: boolean; agent: SshAgent; git: boolean; gitUsesWindowsSsh: boolean };
  /** `theirs`: the user's own github.com entry, left alone. `existing`: keys already in .ssh. */
  github: { key: SshKey | null; theirs: boolean; existing: string[] };
  servers: SshServer[];
  /** The SSH config file. */
  config: string;
};

/** The Add server form. `copy`: copy the PEM into .ssh\keys, or use it where it is. */
export type SshServerForm = { name: string; hostName: string; user: string; port: number; pem: string; copy: boolean };

/** How a connection test went. `published`: for GitHub, whether its key matches GitHub's published one. */
export type SshTest =
  | { result: 'connected'; account: string | null }
  | { result: 'needsTrust'; host: string; fingerprints: string[]; published: boolean | null }
  | { result: 'failed'; message: string };
