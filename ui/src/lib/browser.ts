/*
 * A stand-in for the background part, used only when the screens are opened in a plain
 * browser with `npm run ui:dev`. It keeps a few sample tasks in memory so every screen can
 * be looked at and worked on without building the app. Nothing here runs in Handyman.
 */
import type { ModuleState } from '@/lib/modules';
import type {
  ActivityRow,
  AppLists,
  GeneralSettings,
  OwnFiles,
  Asking,
  MemoryView,
  PauseView,
  QuickItem,
  Recipe,
  RunResult,
  RunRow,
  IconsView,
  ShortcutView,
  SshOverview,
  SshServer,
  SshServerForm,
  TaskPlan,
  TaskView,
  Trigger,
} from '@/lib/types';

const GB = 1024 ** 3;
const MB = 1024 ** 2;
const hoursAgo = (h: number) => new Date(Date.now() - h * 3_600_000).toISOString().replace(/\.\d+Z$/, 'Z');

export const MODULES: ModuleState[] = [
  {
    id: 'cleaning',
    name: 'Cleaning',
    summary: 'Clears Temp folders, old screenshots and old Downloads, and empties the Recycle Bin.',
    phase: 2,
    on: true,
    actions: [
      { kind: 'clearTemp', name: 'Clear Temp folder', release: 'v1', guard: 'preview', needsAdmin: false },
      { kind: 'clearWindowsTemp', name: 'Clear Windows Temp folder', release: 'v1', guard: 'preview', needsAdmin: true },
      { kind: 'emptyRecycleBin', name: 'Empty Recycle Bin', release: 'v1', guard: 'preview', needsAdmin: false },
      { kind: 'clearOldScreenshots', name: 'Clear old screenshots', release: 'v1', guard: 'preview', needsAdmin: false },
      { kind: 'clearOldDownloads', name: 'Clear old Downloads', release: 'v1', guard: 'preview', needsAdmin: false },
    ],
  },
  {
    id: 'dev-cleaning',
    name: 'Developer cleaning',
    summary: "Deletes build folders in projects you haven't touched for a while, and clears developer caches.",
    phase: 3,
    on: true,
    actions: [
      { kind: 'cleanProjectFolders', name: 'Clean project build folders', release: 'v1', guard: 'preview', needsAdmin: false },
      { kind: 'gradleCleanup', name: 'Gradle cleanup', release: 'v1', guard: 'preview', needsAdmin: false },
      { kind: 'clearPackageCaches', name: 'Clear package manager caches', release: 'v1', guard: 'preview', needsAdmin: false },
    ],
  },
  {
    id: 'organising',
    name: 'Organising',
    summary: 'Sorts new files into folders by type, and can undo every move.',
    phase: 4,
    on: true,
    actions: [
      { kind: 'organiseDownloads', name: 'Organise Downloads', release: 'v1', guard: 'preview', needsAdmin: false },
      { kind: 'organiseDesktop', name: 'Organise Desktop', release: 'v1', guard: 'preview', needsAdmin: false },
      { kind: 'sortScreenshotsByMonth', name: 'Sort screenshots by month', release: 'v1', guard: 'preview', needsAdmin: false },
      { kind: 'organiseFolder', name: 'Organise a folder you pick', release: 'v1', guard: 'preview', needsAdmin: false },
    ],
  },
  {
    id: 'power',
    name: 'Power and apps',
    summary: 'Shut down, restart, close everything (VPNs last), a shutdown timer and free up memory.',
    phase: 5,
    on: true,
    actions: [
      { kind: 'shutDown', name: 'Shut down', release: 'v1', guard: 'confirm', needsAdmin: false },
      { kind: 'restart', name: 'Restart', release: 'v1', guard: 'confirm', needsAdmin: false },
      { kind: 'signOut', name: 'Sign out', release: 'v1', guard: 'confirm', needsAdmin: false },
      { kind: 'sleep', name: 'Sleep', release: 'v1', guard: 'none', needsAdmin: false },
      { kind: 'hibernate', name: 'Hibernate', release: 'v1', guard: 'none', needsAdmin: false },
      { kind: 'lock', name: 'Lock', release: 'v1', guard: 'none', needsAdmin: false },
      { kind: 'closeEverything', name: 'Close everything', release: 'v1', guard: 'confirm', needsAdmin: false },
      { kind: 'closeApps', name: 'Close apps', release: 'v1', guard: 'confirm', needsAdmin: false },
    ],
  },
  {
    id: 'shortcuts',
    name: 'Keyboard shortcuts',
    summary: 'Run any task with keys you pick, from anywhere, even with the window closed.',
    phase: 2,
    on: true,
    actions: [],
  },
  { id: 'ssh', name: 'SSH', summary: 'Sets up your GitHub SSH key, and adds servers from a .pem file so you can connect by a short name.', phase: 6, on: true, actions: [] },
  {
    id: 'custom',
    name: 'Custom tasks',
    summary: 'Run a command or program as a step in any task.',
    phase: 7,
    on: true,
    actions: [{ kind: 'runCommand', name: 'Run a command', release: 'v1', guard: 'none', needsAdmin: false, runsCode: true }],
  },
];

const weekly = (day: 'sun' | 'sat', time = '20:00'): Trigger => ({ type: 'schedule', repeat: 'weekly', days: [day], time, catchUp: true });

const DOWNLOADS = 'C:\\Users\\you\\Downloads';

/** The folders the stand-in "finds" for project tasks, as the real module does from the PC. */
const CODE_FOLDERS = ['C:\\Users\\you\\source\\repos', 'D:\\Projects', 'D:\\Work'];

/** The ready-made tasks, as Handyman makes them, and one task of the user's own. */
const recipes: Recipe[] = [
  { format: 1, name: 'Clear Temp folder', enabled: true, when: [{ type: 'startup' }], if: [], do: [{ type: 'clearTemp', olderThanDays: 2 }], builtin: 'clear-temp' },
  { format: 1, name: 'Empty Recycle Bin', enabled: true, when: [weekly('sun')], if: [], do: [{ type: 'emptyRecycleBin', olderThanDays: 30 }], builtin: 'empty-recycle-bin' },
  { format: 1, name: 'Clear old screenshots', enabled: true, when: [weekly('sun')], if: [], do: [{ type: 'clearOldScreenshots', olderThanDays: 30 }], builtin: 'clear-old-screenshots' },
  {
    format: 1,
    name: 'Clear old Downloads',
    enabled: false,
    when: [weekly('sun')],
    if: [],
    do: [{ type: 'clearOldDownloads', olderThanDays: 30, types: ['installers', 'archives'] }],
    builtin: 'clear-old-downloads',
  },
  {
    format: 1,
    name: 'Clean project build folders',
    enabled: true,
    when: [weekly('sun', '21:00')],
    if: [{ type: 'projectNotChangedFor', days: 14 }, { type: 'pluggedIn' }],
    do: [{ type: 'cleanProjectFolders', roots: ['D:\\Projects', 'D:\\Work'] }],
    builtin: 'clean-project-folders',
  },
  {
    format: 1,
    name: 'Gradle cleanup',
    enabled: true,
    when: [{ type: 'schedule', repeat: 'monthly', days: [], time: '11:00', catchUp: true }],
    if: [{ type: 'pluggedIn' }],
    do: [{ type: 'gradleCleanup', roots: ['D:\\Projects', 'D:\\Work'] }],
    builtin: 'gradle-cleanup',
  },
  {
    format: 1,
    name: 'Clear package manager caches',
    enabled: false,
    when: [{ type: 'schedule', repeat: 'monthly', days: [], time: '11:30', catchUp: true }],
    if: [{ type: 'pluggedIn' }],
    do: [{ type: 'clearPackageCaches', tools: ['npm', 'pip', 'cargo'] }],
    builtin: 'clear-package-caches',
  },
  {
    format: 1,
    name: 'Quick clean-up',
    enabled: true,
    when: [{ type: 'shortcut', keys: 'Win+Ctrl+Alt+1' }],
    if: [],
    do: [{ type: 'clearTemp', olderThanDays: 1 }, { type: 'emptyRecycleBin' }],
  },
  {
    format: 1,
    name: 'Organise Downloads',
    enabled: true,
    when: [{ type: 'newFile', folder: DOWNLOADS }],
    if: [],
    do: [{ type: 'organiseDownloads' }],
    builtin: 'organise-downloads',
  },
  {
    format: 1,
    name: 'Organise Desktop',
    enabled: false,
    when: [{ type: 'newFile', folder: 'C:\\Users\\you\\Desktop' }],
    if: [],
    do: [{ type: 'organiseDesktop' }],
    builtin: 'organise-desktop',
  },
  {
    format: 1,
    name: 'Sort screenshots by month',
    enabled: false,
    when: [{ type: 'schedule', repeat: 'monthly', days: [], time: '10:00', catchUp: true }],
    if: [],
    do: [{ type: 'sortScreenshotsByMonth', leaveThisMonth: true }],
    builtin: 'sort-screenshots-by-month',
  },
  // Power and apps: a shortcut only opens the confirmation box, so these start on.
  ...(
    [
      ['Shut down', 'shutDown', 'S', 'shut-down'],
      ['Restart', 'restart', 'R', 'restart'],
      ['Close everything', 'closeEverything', 'Q', 'close-everything'],
    ] as const
  ).map(
    ([name, type, key, builtin]): Recipe => ({
      format: 1,
      name,
      enabled: true,
      when: [{ type: 'shortcut', keys: `Win+Ctrl+Alt+${key}` }],
      if: [],
      do: [{ type }],
      builtin,
    }),
  ),
  {
    format: 1,
    name: 'Update apps',
    enabled: true,
    when: [weekly('sat', '09:00')],
    if: [{ type: 'pluggedIn' }],
    do: [{ type: 'runCommand', shell: 'powerShell', command: 'winget upgrade --all --silent --accept-source-agreements', timeLimitMinutes: 30 }],
  },
];

let nextId = 1;
const tasks: TaskView[] = recipes.map((recipe) => ({
  id: nextId++,
  name: recipe.name,
  enabled: recipe.enabled,
  recipe,
  problem: null,
  waiting: null,
  lastRun: null,
  nextRun: recipe.when[0]?.type === 'schedule' && recipe.enabled ? nextSunday(recipe.when[0].time) : null,
  busy: false,
  createdAt: hoursAgo(1400),
  updatedAt: hoursAgo(1400),
}));

function nextSunday(time: string) {
  const [hours, minutes] = time.split(':').map(Number);
  const date = new Date();
  date.setDate(date.getDate() + ((7 - date.getDay()) % 7 || 7));
  date.setHours(hours, minutes, 0, 0);
  return date.toISOString().replace(/\.\d+Z$/, 'Z');
}

let nextRun = 1;
const runs: RunRow[] = [];
const activity: ActivityRow[] = [];

function record(
  task: TaskView,
  run: Omit<RunRow, 'id' | 'taskId' | 'taskName' | 'changedBytes'> & { changedBytes?: number },
  lines: Omit<ActivityRow, 'id' | 'runId'>[] = [],
) {
  const row: RunRow = { id: nextRun++, taskId: task.id, taskName: task.name, changedBytes: run.freedBytes, ...run };
  runs.unshift(row);
  lines.forEach((line, i) =>
    activity.push({
      id: activity.length + i + 1,
      runId: row.id,
      ...(line.kind === 'moved' || line.kind === 'recycled'
        ? { undo: { expiresAt: new Date(+new Date(line.at) + 30 * 86_400_000).toISOString(), undoneAt: null } }
        : {}),
      ...line,
    }),
  );
  task.lastRun = row;
  return row;
}

// Eight weeks of history, oldest first: Temp at most starts, the weekly tasks on Sundays.
const TEMP_FREED = [0.42, 0.31, 0.55, 0.28, 0.61, 0.37, 0.49, 0.64];
const BIN_FREED = [1.9, 0.6, 2.4, 0.9, 1.1, 3.2, 0.8, 1.6];
for (let week = 7; week >= 0; week -= 1) {
  const sunday = week * 168 + 30;
  const i = 7 - week;
  record(tasks[0], {
    startedBy: 'startup',
    startedAt: hoursAgo(sunday + 20),
    finishedAt: hoursAgo(sunday + 20),
    outcome: 'done',
    freedBytes: TEMP_FREED[i] * GB,
    summary: `Deleted ${310 + i * 47} items, ${i % 3} skipped`.replace(', 0 skipped', ''),
  });
  record(tasks[1], {
    startedBy: 'schedule',
    startedAt: hoursAgo(sunday),
    finishedAt: hoursAgo(sunday),
    outcome: 'done',
    freedBytes: BIN_FREED[i] * GB,
    summary: `Emptied ${12 + i * 3} items from the Recycle Bin`,
  });
  record(tasks[2], {
    startedBy: 'schedule',
    startedAt: hoursAgo(sunday - 0.1),
    finishedAt: hoursAgo(sunday - 0.1),
    outcome: 'done',
    freedBytes: 0,
    changedBytes: (40 + i * 6) * MB,
    summary: `Sent ${9 + i} screenshots to the Recycle Bin`,
  });
}
record(
  tasks[0],
  { startedBy: 'startup', startedAt: hoursAgo(5), finishedAt: hoursAgo(5), outcome: 'done', freedBytes: 640 * MB, summary: 'Deleted 1,204 items, 3 skipped' },
  [
    { at: hoursAgo(5), kind: 'deleted', path: 'C:\\Users\\you\\AppData\\Local\\Temp\\setup-4471', detail: null, bytes: 412 * MB },
    { at: hoursAgo(5), kind: 'deleted', path: 'C:\\Users\\you\\AppData\\Local\\Temp\\npm-cache-tmp', detail: null, bytes: 96 * MB },
    { at: hoursAgo(5), kind: 'skipped', path: 'C:\\Users\\you\\AppData\\Local\\Temp\\chrome_drag', detail: 'In use by Google Chrome', bytes: null },
  ],
);

// The user's own command, a day ago, with what it printed.
record(
  tasks[tasks.length - 1],
  { startedBy: 'schedule', startedAt: hoursAgo(26), finishedAt: hoursAgo(25.9), outcome: 'done', freedBytes: 0, summary: 'Ran 1 command' },
  [
    { at: hoursAgo(25.9), kind: 'ran', path: null, detail: 'PowerShell: winget upgrade --all --silent --accept-source-agreements', bytes: 0 },
    {
      at: hoursAgo(25.9),
      kind: 'output',
      path: null,
      detail: [
        'Name               Id                  Version  Available',
        '----------------------------------------------------------',
        'Git                Git.Git             2.51.2   2.52.0',
        'Visual Studio Code Microsoft.VSCode    1.106.3  1.107.0',
        '2 upgrades available.',
        '',
        '(1/2) Found Git [Git.Git] Version 2.52.0',
        'Downloading https://github.com/git-for-windows/git/releases/download/v2.52.0.windows.1/Git-2.52.0-64-bit.exe',
        'Successfully verified installer hash',
        'Starting package install...',
        'Successfully installed',
        '(2/2) Found Visual Studio Code [Microsoft.VSCode] Version 1.107.0',
        'Successfully verified installer hash',
        'Starting package install...',
        'Successfully installed',
      ].join('\n'),
      bytes: null,
    },
  ],
);

/** A sample task by its name. */
function named(name: string): TaskView {
  const task = tasks.find((task) => task.name === name);
  if (!task) throw new Error(`No sample task named ${name}`);
  return task;
}

// New files sorted out of Downloads two hours ago.
const SORTED: [string, string, number][] = [
  ['Invoice-2026-11.pdf', 'Documents\\Invoices', 0.4],
  ['IMG_20261208_1932.jpg', 'Images', 3.1],
  ['node-v24.11.0-x64.msi', 'Installers', 31],
  ['brand-assets.zip', 'Archives', 18.6],
];
record(
  named('Organise Downloads'),
  { startedBy: 'newFile', startedAt: hoursAgo(2), finishedAt: hoursAgo(2), outcome: 'done', freedBytes: 0, summary: 'Moved 4 files, 1 skipped' },
  [
    ...SORTED.map(([name, folder, mb]) => ({
      at: hoursAgo(2),
      kind: 'moved',
      path: `${DOWNLOADS}\\${name}`,
      detail: `${DOWNLOADS}\\${folder}\\${name}`,
      bytes: mb * MB,
    })),
    { at: hoursAgo(2), kind: 'skipped', path: `${DOWNLOADS}\\ubuntu-26.04.iso.crdownload`, detail: 'Still downloading, so it stays.', bytes: null },
  ],
);
named('Organise Downloads').lastRun!.changedBytes = 0;

/** Whether the first-run setup is done. Open the screens with ?setup to see it. */
let setupDone = typeof location === 'undefined' || !location.search.includes('setup');

const listeners = new Set<() => void>();
export function subscribe(callback: () => void) {
  listeners.add(callback);
  return () => void listeners.delete(callback);
}
const changed = () => listeners.forEach((callback) => callback());

const TEMP = 'C:\\Users\\you\\AppData\\Local\\Temp';

/* Phase 5: power and apps, the confirmation box, the quick menu, pause and memory. */
const POWER: [string, string][] = [
  ['shutDown', 'Shut down'],
  ['restart', 'Restart'],
  ['signOut', 'Sign out'],
  ['sleep', 'Sleep'],
  ['lock', 'Lock'],
  ['closeEverything', 'Close everything'],
];
let timerAt: string | null = null;
let pause: PauseView = { how: null, until: null };
const ART = [
  '+--[ED25519 256]--+',
  '|        .o+=*o.  |',
  '|       . +=B.+   |',
  '|      . o.O.* .  |',
  '|       + =.B o   |',
  '|      . S =.+    |',
  '|       o + o.o   |',
  '|      . . =...   |',
  '|       . o.oE    |',
  '|        ..o.     |',
  '+----[SHA256]-----+',
].join('\n');
const ssh: SshOverview = {
  tools: { openssh: true, agent: 'disabled', git: true, gitUsesWindowsSsh: false },
  github: {
    key: {
      path: 'C:\\Users\\you\\.ssh\\id_ed25519_github',
      publicKey: 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIK3m7Jd0vQ9yFz1p4sXwL2uB8rT6eYhN0cG5aVqMx1Rk you@example.com',
      fingerprint: 'ED25519 SHA256:7q2Hk1mB9xJcP0vYdL4tR8sWn3eF6gZaU5oQiKbM2Ns',
      art: ART,
    },
    theirs: false,
    existing: [],
  },
  servers: [
    { name: 'prod-api', hostName: '203.0.113.10', user: 'ubuntu', port: 22, identityFile: '~/.ssh/keys/prod-api.pem', keyFound: true },
    { name: 'staging', hostName: 'staging.example.com', user: 'ec2-user', port: 2222, identityFile: '~/.ssh/keys/staging.pem', keyFound: true },
  ],
  config: 'C:\\Users\\you\\.ssh\\config',
};
const trusted = new Set<string>(['github.com', 'prod-api']);

let appLists: AppLists = { neverClose: ['onenote.exe'], alsoClose: ['slack.exe', 'steam.exe'] };
let general: GeneralSettings = { activityDays: 90, quiet: false, checkForUpdates: false };
let lastChecked: string | null = null;

const DOCUMENTS = 'C:\\Users\\you\\Documents';

/** A recipe file someone shared, as the Open box would bring it in. */
const SHARED_RECIPE: Recipe = {
  format: 1,
  name: 'Weekly dev tidy',
  enabled: false,
  when: [{ type: 'schedule', repeat: 'weekly', days: ['sun'], time: '21:00', catchUp: true }],
  if: [{ type: 'pluggedIn' }],
  do: [
    { type: 'cleanProjectFolders', roots: ['D:\\code'], projectTypes: ['node'] },
    { type: 'runCommand', shell: 'powerShell', command: 'npm cache verify', timeLimitMinutes: 10 },
  ],
};
let ownFiles: OwnFiles = 'recycleBin';
const appKeys: Record<string, string | null> = {};

/** Each task's shortcut icons, as the stand-in keeps them. */
const taskIcons = new Map<number, IconsView>();
const APP_SHORTCUTS: [string, string, string][] = [
  ['quick', 'Quick menu', 'Win+Ctrl+Alt+H'],
  ['timer', 'Shutdown timer', 'Win+Ctrl+Alt+T'],
  ['cleanUp', 'Clean up now', 'Win+Ctrl+Alt+C'],
];
const MEMORY: MemoryView = {
  total: 16 * GB,
  used: 11.2 * GB,
  apps: [
    { name: 'Google Chrome', exe: 'chrome.exe', bytes: 2.9 * GB, processes: 31, open: true, kept: false },
    { name: 'Docker Desktop', exe: 'docker desktop.exe', bytes: 1.6 * GB, processes: 4, open: false, kept: false },
    { name: 'Visual Studio Code', exe: 'code.exe', bytes: 1.3 * GB, processes: 14, open: true, kept: false },
    { name: 'Microsoft Teams', exe: 'ms-teams.exe', bytes: 820 * MB, processes: 6, open: true, kept: false },
    { name: 'Slack', exe: 'slack.exe', bytes: 610 * MB, processes: 5, open: false, kept: false },
    { name: 'Spotify', exe: 'spotify.exe', bytes: 340 * MB, processes: 4, open: true, kept: false },
    { name: 'OneNote', exe: 'onenote.exe', bytes: 290 * MB, processes: 1, open: true, kept: true },
    { name: 'Steam', exe: 'steam.exe', bytes: 180 * MB, processes: 3, open: false, kept: false },
  ],
};

/** The confirmation box opened in a plain browser shows a shut down being asked. */
function sampleAsking(): Asking | null {
  if (!location.hash.startsWith('#confirm')) return null;
  const stage = new URLSearchParams(location.hash.split('?')[1] ?? '').get('stage') ?? 'ask';
  const base = {
    id: 1,
    title: 'Shut down?',
    taskName: 'Shut down',
    kind: 'shutDown',
    startedBy: stage === 'countdown' ? 'schedule' : 'shortcut',
    ticks: { cleanUpFirst: true, closeEverythingFirst: true },
    steps: ['Shut down'],
    closing: ['Google Chrome', 'Visual Studio Code', 'Microsoft Teams', 'Slack', 'Work VPN'],
  };
  const soon = (seconds: number) => new Date(Date.now() + seconds * 1000).toISOString();
  switch (stage) {
    case 'countdown':
      return { ...base, stage: 'countdown', endsAt: soon(52) };
    case 'working':
      return { ...base, stage: 'working', progress: 'Closing apps…' };
    case 'stuck':
      return { ...base, stage: 'stuck', apps: ['Microsoft Word', 'Notepad'] };
    case 'lastChance':
      return { ...base, stage: 'lastChance', what: 'Shutting down', endsAt: soon(8) };
    default:
      return { ...base, stage: 'ask' };
  }
}

function quickItems(): QuickItem[] {
  const keysFor: Record<string, string> = { shutDown: 'Win+Ctrl+Alt+S', restart: 'Win+Ctrl+Alt+R', closeEverything: 'Win+Ctrl+Alt+Q' };
  const items: QuickItem[] = POWER.map(([kind, name]) => ({
    id: `action:${kind}`,
    label: name,
    group: 'Power and apps',
    keys: keysFor[kind] ?? null,
    detail: null,
  }));
  items.push({ id: 'timer', label: 'Shutdown timer', group: 'Power and apps', keys: 'Win+Ctrl+Alt+T', detail: 'shut down later' });
  for (const task of tasks) {
    if (task.recipe?.builtin && ['shut-down', 'restart', 'close-everything'].includes(task.recipe.builtin)) continue;
    items.push({ id: `task:${task.id}`, label: task.name, group: 'Tasks', keys: null, detail: task.enabled ? null : 'off' });
  }
  items.push(
    { id: 'cleanUp', label: 'Clean up now', group: 'Handyman', keys: 'Win+Ctrl+Alt+C', detail: 'run every cleaning task' },
    pause.how
      ? { id: 'pause:off', label: 'Turn tasks back on', group: 'Handyman', keys: null, detail: 'resume' }
      : { id: 'pause:hour', label: 'Pause all tasks for an hour', group: 'Handyman', keys: null, detail: 'stop wait' },
    { id: 'open', label: 'Open Handyman', group: 'Handyman', keys: null, detail: 'window' },
  );
  return items;
}

/** Whether a task asks before it runs: it shuts down, restarts, signs out or closes apps. */
function needsYes(recipe: Recipe): boolean {
  const guards = new Map(MODULES.flatMap((module) => module.actions).map((action) => [action.kind, action.guard]));
  return recipe.do.some((step) => guards.get(step.type) === 'confirm');
}

function shortcutList(): ShortcutView[] {
  const own = APP_SHORTCUTS.map(([id, name, usual]) => {
    const keys = id in appKeys ? appKeys[id] : usual;
    return { id, name, keys, usual, taskId: null, on: keys !== null, dontAsk: null, problem: null };
  });
  const fromTasks = tasks
    .filter((task) => task.recipe?.when.some((when) => when.type === 'shortcut'))
    .map((task) => {
      const when = task.recipe!.when.find((w) => w.type === 'shortcut') as { type: 'shortcut'; keys: string; dontAsk?: boolean };
      return {
        id: `task:${task.id}`,
        name: task.name,
        keys: when.keys,
        usual: null,
        taskId: task.id,
        on: task.enabled,
        dontAsk: needsYes(task.recipe!) ? (when.dontAsk ?? false) : null,
        problem: null,
      };
    });
  return [...own, ...fromTasks];
}
const SHOTS = 'C:\\Users\\you\\OneDrive\\Pictures\\Screenshots';

function samplePlan(task: TaskView): TaskPlan {
  const step = task.recipe!.do[0];
  const action = MODULES.flatMap((m) => m.actions).find((a) => a.kind === step.type);
  const base = { taskId: task.id, taskName: task.name, madeAt: new Date().toISOString() };
  const planned = { step, name: action?.name ?? step.type, guard: action?.guard ?? 'preview' } as const;
  if (step.type === 'clearTemp') {
    const found: [string, number, number][] = [
      ['setup-4471', 412 * MB, 6],
      ['npm-cache-tmp', 96 * MB, 3],
      ['chrome_installer.log', 2 * MB, 9],
      ['vs_setup_bootstrapper_202611.json', 41_000, 22],
      // A real Temp folder has a long tail of small leftovers, so the preview's long list can be tried here.
      ...Array.from({ length: 60 }, (_, i): [string, number, number] => [`tomcat.${9_000_000_000 + i * 7919}.8080`, (i % 9) * 4096 + 512, 1 + (i % 3)]),
    ];
    return {
      ...base,
      steps: [
        {
          ...planned,
          items: found.map(([name, bytes, days]) => ({
            change: 'deleteForever',
            path: `${TEMP}\\${name}`,
            to: null,
            group: 'Temp folder',
            bytes,
            modified: hoursAgo(days * 24),
            detail: null,
          })),
          skipped: [{ path: `${TEMP}\\OneDriveLogs`, why: "Holds OneDrive files that aren't on this PC." }],
        },
      ],
    };
  }
  if (step.type === 'clearOldScreenshots') {
    return {
      ...base,
      steps: [
        {
          ...planned,
          warning: `${SHOTS} is in OneDrive. Anything sent to the Recycle Bin from there is deleted from OneDrive on your other devices too.`,
          items: [41, 38, 35, 33].map((days, i) => ({
            change: 'toRecycleBin',
            path: `${SHOTS}\\Screenshot 2026-11-0${i + 1} 10150${i}.png`,
            to: null,
            group: 'Screenshots',
            bytes: (1.4 + i * 0.3) * MB,
            modified: hoursAgo(days * 24),
            detail: null,
          })),
          skipped: [],
        },
      ],
    };
  }
  if (step.type === 'organiseDownloads' || step.type === 'organiseDesktop' || step.type === 'organiseFolder') {
    const found: [string, string, number, number][] = [
      ['Q4-report-final.docx', 'Documents', 0.2, 1],
      ['Screenshot 2026-12-08 141502.png', 'Images', 0.9, 1],
      ['vlc-3.0.23-win64.exe', 'Installers', 44, 2],
      ['Invoice-2026-12.pdf', 'Documents\\Invoices', 0.3, 3],
      ['holiday-clips.mp4', 'Videos', 212, 4],
    ];
    return {
      ...base,
      steps: [
        {
          ...planned,
          items: found.map(([name, folder, mb, days]) => ({
            change: 'move',
            path: `${DOWNLOADS}\\${name}`,
            to: `${DOWNLOADS}\\${folder}\\${name}`,
            group: folder.split('\\')[0],
            bytes: mb * MB,
            modified: hoursAgo(days * 24),
            detail: null,
          })),
          skipped: [{ path: `${DOWNLOADS}\\setup.exe.crdownload`, why: 'Still downloading, so it stays.' }],
        },
      ],
    };
  }
  if (step.type === 'sortScreenshotsByMonth') {
    return {
      ...base,
      steps: [
        {
          ...planned,
          items: ['2026-10-14 093011', '2026-10-30 171245', '2026-11-03 101502', '2026-11-21 154410'].map((stamp, i) => ({
            change: 'move',
            path: `${SHOTS}\\Screenshot ${stamp}.png`,
            to: `${SHOTS}\\${stamp.slice(0, 7)}\\Screenshot ${stamp}.png`,
            group: stamp.slice(0, 7),
            bytes: (1.1 + i * 0.2) * MB,
            modified: hoursAgo((50 - i * 10) * 24),
            detail: null,
          })),
          skipped: [],
        },
      ],
    };
  }
  const NODE = 'Made again by npm install and your next build.';
  const FLUTTER = 'Made again by flutter pub get and your next build.';
  const folders: [string, string, number, number, string][] = [
    ['D:\\Projects\\shop-app', 'node_modules', 1.42, 41, NODE],
    ['D:\\Work\\billing-api', 'target', 1.18, 30, 'Made again by your next cargo build.'],
    ['D:\\Projects\\habit-flutter', 'build', 0.94, 22, FLUTTER],
    ['D:\\Work\\admin-portal', 'node_modules', 0.72, 19, NODE],
    ['D:\\Projects\\habit-flutter\\android', '.gradle', 0.68, 22, 'Made again by your next Gradle build.'],
    ['D:\\Projects\\old-site', 'node_modules', 0.38, 210, NODE],
    ['D:\\Projects\\habit-flutter', '.dart_tool', 0.31, 22, FLUTTER],
    ['D:\\Work\\admin-portal', '.next', 0.12, 19, NODE],
    ['D:\\Work\\invoices', 'obj', 0.09, 64, 'Made again by your next dotnet build.'],
    ['D:\\Work\\invoices', 'bin', 0.07, 64, 'Made again by your next dotnet build.'],
  ];
  return {
    ...base,
    steps: [
      {
        ...planned,
        items: folders.map(([folder, group, gb, days, detail]) => ({
          change: 'deleteForever',
          path: `${folder}\\${group}`,
          to: null,
          group,
          bytes: Math.round(gb * GB),
          modified: hoursAgo(days * 24),
          detail,
        })),
        skipped: [
          { path: 'D:\\Projects\\handyman', why: 'Changed today, so its build folders stay.' },
          { path: 'D:\\Work\\checkout-web', why: 'Changed 3 days ago, so its build folders stay.' },
        ],
      },
    ],
  };
}

const previews = new Map<number, TaskPlan>();
const neverTouch: string[] = ['D:\\Photos'];
const find = (id: number) => {
  const task = tasks.find((t) => t.id === id);
  if (!task) throw 'That task no longer exists.';
  return task;
};

export async function call<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  await new Promise((resolve) => setTimeout(resolve, 120));
  const id = args.id as number;
  const answer = ((): unknown => {
    switch (command) {
      case 'tasks_list':
        return [...tasks].sort((a, b) => a.name.localeCompare(b.name));
      case 'task_get':
        return find(id);
      case 'task_save': {
        const recipe = args.recipe as Recipe;
        if (!recipe.name.trim()) throw 'Give the task a name.';
        if (id) {
          const task = find(id);
          Object.assign(task, { name: recipe.name, enabled: recipe.enabled, recipe, updatedAt: new Date().toISOString() });
          return task;
        }
        const task: TaskView = {
          id: nextId++,
          name: recipe.name,
          enabled: recipe.enabled,
          recipe,
          problem: null,
          waiting: null,
          lastRun: null,
          nextRun: null,
          busy: false,
          createdAt: new Date().toISOString(),
          updatedAt: new Date().toISOString(),
        };
        tasks.push(task);
        return task;
      }
      case 'task_duplicate': {
        const original = find(id);
        if (!original.recipe) throw "This task can't be read, so it can't be copied.";
        const taken = new Set(tasks.map((task) => task.name.toLowerCase()));
        let name = `${original.name} (copy)`;
        for (let n = 2; taken.has(name.toLowerCase()); n += 1) name = `${original.name} (copy ${n})`;
        const when = original.recipe.when.filter((trigger) => trigger.type !== 'shortcut');
        const { builtin: _builtin, ...rest } = structuredClone(original.recipe);
        const recipe: Recipe = { ...rest, name, enabled: false, when: when.length ? when : [{ type: 'button' }] };
        const copy: TaskView = {
          ...original,
          id: nextId++,
          name,
          enabled: false,
          recipe,
          lastRun: null,
          nextRun: null,
          waiting: null,
          busy: false,
          createdAt: new Date().toISOString(),
          updatedAt: new Date().toISOString(),
        };
        tasks.push(copy);
        return copy;
      }
      case 'task_delete':
        tasks.splice(tasks.indexOf(find(id)), 1);
        return null;
      case 'task_set_enabled':
        return Object.assign(find(id), { enabled: args.enabled as boolean });
      case 'task_preview': {
        const plan = samplePlan(find(id));
        previews.set(id, plan);
        return plan;
      }
      case 'task_waiting_preview':
        return previews.get(id) ?? null;
      case 'task_run': {
        const task = find(id);
        const approve = args.approve as { keep: { path: string; modified: string | null }[] } | null;
        const plan = (approve && previews.get(id)) || samplePlan(task);
        if (plan.steps.some((s) => s.guard === 'confirm') && !args.confirmed) {
          return { result: 'needsConfirm', plan } satisfies RunResult;
        }
        const items = plan.steps
          .flatMap((s) => s.items)
          .filter((item) => !approve?.keep.some((kept) => kept.path === item.path && (kept.modified ?? null) === (item.modified ?? null)));
        const changedBytes = items.reduce((sum, item) => sum + item.bytes, 0);
        const recycled = items.some((item) => item.change === 'toRecycleBin');
        const moved = items.some((item) => item.change === 'move');
        previews.delete(id);
        task.waiting = null;
        // Runs take a moment, in the background, as they do in the app.
        task.busy = true;
        setTimeout(changed);
        return new Promise((resolve) =>
          setTimeout(() => {
            task.busy = false;
            const now = new Date().toISOString();
            const run = record(
              task,
              {
                startedBy: 'button',
                startedAt: now,
                finishedAt: now,
                outcome: 'done',
                freedBytes: recycled || moved ? 0 : changedBytes,
                changedBytes: moved ? 0 : changedBytes,
                summary: moved
                  ? `Moved ${items.length} files`
                  : recycled
                    ? `Sent ${items.length} items to the Recycle Bin`
                    : `Deleted ${items.length} items`,
              },
              items.map((item) => ({
                at: now,
                kind: moved ? 'moved' : recycled ? 'recycled' : 'deleted',
                path: item.path,
                detail: moved ? item.to : null,
                bytes: item.bytes,
              })),
            );
            setTimeout(changed);
            resolve({ result: 'recorded', run } satisfies RunResult);
          }, 1400),
        );
      }
      case 'task_stop':
        return false;
      case 'runs_list': {
        const before = args.before as number | null;
        return runs.filter((r) => before === null || r.id < before).slice(0, (args.limit as number | null) ?? 50);
      }
      case 'run_activity':
        return activity.filter((line) => line.runId === id);
      case 'activity_undo': {
        let putBack = 0;
        for (const lineId of args.ids as number[]) {
          const line = activity.find((l) => l.id === lineId);
          if (line?.undo && line.undo.undoneAt === null) {
            line.undo.undoneAt = new Date().toISOString();
            putBack += 1;
          }
        }
        return {
          putBack,
          problems: [],
          sentence: putBack === 0 ? 'Nothing to undo' : putBack === 1 ? 'Put back 1 file' : `Put back ${putBack} files`,
        };
      }
      case 'activity_totals': {
        const now = new Date();
        const monday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - ((now.getDay() + 6) % 7));
        const month = new Date(now.getFullYear(), now.getMonth(), 1).getTime();
        const freedByWeek = Array.from({ length: 8 }, (_, i) => {
          const from = new Date(monday.getFullYear(), monday.getMonth(), monday.getDate() - (7 - i) * 7).getTime();
          const to = from + 7 * 86_400_000;
          return runs.filter((r) => +new Date(r.startedAt) >= from && +new Date(r.startedAt) < to).reduce((sum, r) => sum + r.freedBytes, 0);
        });
        const freedThisMonth = runs.filter((r) => +new Date(r.startedAt) >= month).reduce((sum, r) => sum + r.freedBytes, 0);
        return { freedThisMonth, freedByWeek };
      }
      case 'never_touch_list':
        return neverTouch;
      case 'never_touch_add': {
        const path = String(args.path);
        if (!/^([a-z]:\\|\\\\)/i.test(path)) throw `"${path}" needs to be a full path, such as D:\\Photos.`;
        if (!neverTouch.includes(path)) neverTouch.push(path);
        neverTouch.sort();
        return neverTouch;
      }
      case 'never_touch_remove': {
        const at = neverTouch.indexOf(String(args.path));
        if (at >= 0) neverTouch.splice(at, 1);
        return neverTouch;
      }
      case 'setup_state':
        return setupDone;
      case 'setup_finish':
        for (const taskId of (args.turnOn as number[]) ?? []) find(taskId).enabled = true;
        if (typeof args.checkForUpdates === 'boolean') general = { ...general, checkForUpdates: args.checkForUpdates };
        setupDone = true;
        return null;
      case 'drive_space':
        return { drive: 'C:', totalBytes: 476 * GB, freeBytes: 212.4 * GB };
      case 'step_suggestions':
        return (args.kind === 'cleanProjectFolders' && args.setting === 'roots' ? CODE_FOLDERS : []) as T;
      case 'shortcuts_pause':
        return null;
      case 'shortcuts_list':
        return shortcutList();
      case 'app_shortcut_set':
        appKeys[args.id as string] = (args.keys as string | null) ?? null;
        return null;
      case 'shortcut_dont_ask_set': {
        const task = find(args.taskId as number);
        if (!task.recipe || !needsYes(task.recipe)) throw `${task.name} doesn't ask before it runs, so there's nothing to turn off.`;
        task.recipe.when = task.recipe.when.map((when) => (when.type === 'shortcut' ? { ...when, dontAsk: args.dontAsk as boolean } : when));
        return null;
      }
      case 'task_icons':
        return (taskIcons.get(args.taskId as number) ?? { desktop: false, startMenu: false }) as T;
      case 'task_icon_set': {
        find(args.taskId as number);
        const now = taskIcons.get(args.taskId as number) ?? { desktop: false, startMenu: false };
        const next = { ...now, [args.place as string]: args.on as boolean };
        taskIcons.set(args.taskId as number, next);
        return next as T;
      }
      case 'confirm_state':
        return sampleAsking();
      case 'confirm_yes':
      case 'confirm_no':
      case 'confirm_snooze':
      case 'confirm_stuck':
      case 'confirm_cancel':
        return null;
      case 'quick_items':
        return quickItems();
      case 'quick_run':
      case 'action_run':
        return null;
      case 'power_list':
        return POWER;
      case 'timer_get':
        return timerAt ? { at: timerAt } : null;
      case 'timer_set': {
        const at = args.at as string | null;
        if (at) {
          const [hours, minutes] = at.split(':').map(Number);
          const when = new Date();
          when.setHours(hours, minutes, 0, 0);
          if (when.getTime() <= Date.now()) when.setDate(when.getDate() + 1);
          timerAt = when.toISOString();
        } else {
          timerAt = new Date(Date.now() + ((args.minutes as number | null) ?? 60) * 60_000).toISOString();
        }
        changed();
        return { at: timerAt };
      }
      case 'timer_cancel':
        timerAt = null;
        changed();
        return null;
      case 'pause_get':
        return pause;
      case 'pause_set': {
        const how = args.how as string;
        pause =
          how === 'off'
            ? { how: null, until: null }
            : { how: how as PauseView['how'], until: how === 'hour' ? new Date(Date.now() + 3_600_000).toISOString() : null };
        changed();
        return pause;
      }
      case 'memory_overview':
        return MEMORY;
      case 'memory_close': {
        const now = new Date().toISOString();
        const count = (args.apps as string[]).length;
        const run: RunRow = {
          id: nextRun++,
          taskId: null,
          taskName: 'Close apps',
          startedBy: 'button',
          startedAt: now,
          finishedAt: now,
          outcome: 'done',
          freedBytes: 0,
          changedBytes: 0,
          summary: `Closed ${count} ${count === 1 ? 'app' : 'apps'}`,
        };
        runs.unshift(run);
        setTimeout(changed);
        return { result: 'recorded', run } satisfies RunResult;
      }
      case 'ssh_overview':
        return ssh;
      case 'ssh_github_create':
      case 'ssh_github_use':
        return ssh.github.key;
      case 'ssh_copy_public_key':
      case 'ssh_open_github':
      case 'ssh_open_terminal':
      case 'ssh_add_to_agent':
        return null;
      case 'ssh_agent_on':
        ssh.tools.agent = 'running';
        return null;
      case 'ssh_git_use_windows':
        ssh.tools.gitUsesWindowsSsh = true;
        return null;
      case 'pick_path':
        return (args.folder ? 'C:\\Users\\you\\Documents' : 'C:\\Tools\\backup.exe') as T;
      case 'ssh_pick_pem':
        return 'C:\\Users\\you\\Downloads\\lab-key.pem';
      case 'ssh_test': {
        const name = args.name as string;
        if (!trusted.has(name)) {
          const server = ssh.servers.find((s) => s.name === name);
          return { result: 'needsTrust', host: server?.hostName ?? name, fingerprints: ['ED25519 SHA256:Xh2bQ8f4vNw1cZ0pJr7LkT9mYs3uE6aGdH5iKoP2qVc'], published: null };
        }
        return name === 'github.com' ? { result: 'connected', account: 'your-name' } : name === 'staging'
          ? { result: 'failed', message: "The server didn't answer. Check the IP, the port, and that the server's firewall lets you in." }
          : { result: 'connected', account: null };
      }
      case 'ssh_trust':
        trusted.add(args.name as string);
        return { result: 'connected', account: null };
      case 'ssh_server_save': {
        const form = args.server as SshServerForm;
        const original = args.original as string | null;
        const server: SshServer = {
          name: form.name,
          hostName: form.hostName,
          user: form.user,
          port: form.port,
          identityFile: form.copy ? `~/.ssh/keys/${form.name}.pem` : form.pem.replaceAll('\\', '/'),
          keyFound: true,
        };
        const at = ssh.servers.findIndex((s) => s.name === (original ?? form.name));
        if (at >= 0) ssh.servers[at] = server;
        else ssh.servers.push(server);
        return ssh.servers;
      }
      case 'ssh_server_remove':
        ssh.servers = ssh.servers.filter((s) => s.name !== args.name);
        return ssh.servers;
      case 'app_lists_get':
        return appLists;
      case 'app_lists_set':
        appLists = args.lists as AppLists;
        return appLists;
      case 'recipe_export':
        return `${DOCUMENTS}\\${find(id).name}.json`;
      case 'recipe_open': {
        const file = JSON.stringify({ ...SHARED_RECIPE, enabled: true, when: [...SHARED_RECIPE.when, { type: 'shortcut', keys: 'Ctrl+Alt+T' }] }, null, 2);
        return {
          path: `${DOCUMENTS}\\Weekly dev tidy.json`,
          file,
          recipe: SHARED_RECIPE,
          notes: ['Its shortcut, Ctrl+Alt+T, already runs "Tidy Desktop", so it comes without one.'],
        };
      }
      case 'recipe_import': {
        const recipe = { ...(args.recipe as Recipe), enabled: false };
        const task: TaskView = {
          id: nextId++,
          name: recipe.name,
          enabled: false,
          recipe,
          problem: null,
          waiting: null,
          lastRun: null,
          nextRun: null,
          busy: false,
          createdAt: new Date().toISOString(),
          updatedAt: new Date().toISOString(),
        };
        tasks.push(task);
        return task.id;
      }
      case 'backup_save':
        return { path: `${DOCUMENTS}\\Handyman backup 2026-12-09.json`, tasks: tasks.length, settings: 9, unreadable: 0 };
      case 'backup_open':
        return {
          path: `${DOCUMENTS}\\Handyman backup 2026-12-01.json`,
          fingerprint: '5f0c3a9e1d2b4c68',
          plan: {
            madeWith: '0.2.6',
            madeAt: '2026-12-01T18:30:00Z',
            tasks: tasks.map((task) => {
              const runs = task.recipe?.do.some((step) => step.type === 'runCommand');
              return {
                name: task.name,
                enabled: task.enabled && !runs,
                note: runs && task.enabled ? 'It runs a command, so it comes back off. Turn it on after a look.' : null,
              };
            }),
            leftOut: [],
            settings: 9,
            tasksNow: tasks.length,
          },
        };
      case 'backup_restore':
        return {
          tasks: tasks.length,
          keptAt: 'C:\\Users\\you\\AppData\\Roaming\\com.sanjeevnode.handyman\\backups\\Before restore 2026-12-09 140305.json',
        };
      case 'diagnostics_save':
        return `${DOCUMENTS}\\Handyman diagnostics 2026-12-09.txt`;
      case 'update_state':
        return { current: '0.2.7', lastChecked };
      case 'update_check':
        lastChecked = new Date().toISOString();
        return {
          current: '0.2.7',
          latest: { version: '0.2.8', page: 'https://github.com/sanjeevnode/handyman/releases/tag/v0.2.8', publishedAt: '2026-12-08T10:00:00Z' },
          newer: true,
          checkedAt: lastChecked,
        };
      case 'update_open':
        return null;
      case 'general_get':
        return general;
      case 'general_set': {
        const asked = args.settings as GeneralSettings;
        general = { ...asked, activityDays: asked.activityDays === null ? null : Math.max(30, asked.activityDays) };
        return general;
      }
      case 'own_files_get':
        return ownFiles;
      case 'own_files_set':
        ownFiles = args.choice as OwnFiles;
        return ownFiles;
      default:
        throw `The browser stand-in doesn't know "${command}".`;
    }
  })();
  return structuredClone(await answer) as T;
}
