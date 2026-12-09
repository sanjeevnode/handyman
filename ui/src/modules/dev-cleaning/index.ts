import type { UiModule } from '../types';

const PROJECT_TYPES = [
  { value: 'node', label: 'Node' },
  { value: 'flutter', label: 'Flutter' },
  { value: 'android', label: 'Android' },
  { value: 'rust', label: 'Rust' },
  { value: 'python', label: 'Python' },
  { value: 'dotnet', label: '.NET' },
  { value: 'maven', label: 'Maven' },
];

const roots = (settings: Record<string, unknown>) =>
  Array.isArray(settings.roots) ? (settings.roots as string[]).filter((root) => root.trim()) : [];

/** "Node and Rust projects", or "Projects" when none are picked (which means all). */
function kinds(settings: Record<string, unknown>) {
  const picked = Array.isArray(settings.projectTypes)
    ? (settings.projectTypes as string[]).map((id) => PROJECT_TYPES.find((type) => type.value === id)?.label ?? id)
    : [];
  if (picked.length === 0 || picked.length === PROJECT_TYPES.length) return 'Projects';
  const list = picked.length === 1 ? picked[0] : `${picked.slice(0, -1).join(', ')} and ${picked[picked.length - 1]}`;
  return `${list} projects`;
}

const TOOLS = [
  { value: 'npm', label: 'npm', command: 'npm cache clean --force' },
  { value: 'pnpm', label: 'pnpm', command: 'pnpm store prune' },
  { value: 'yarn', label: 'Yarn', command: 'yarn cache clean' },
  { value: 'pip', label: 'pip', command: 'pip cache purge' },
  { value: 'dart', label: 'Dart and Flutter', command: 'dart pub cache clean' },
  { value: 'cargo', label: 'Cargo', command: '' },
  { value: 'nuget', label: 'NuGet', command: 'dotnet nuget locals all --clear' },
];

const tools = (settings: Record<string, unknown>) =>
  Array.isArray(settings.tools) ? (settings.tools as string[]).filter((id) => TOOLS.some((tool) => tool.value === id)) : [];

const cargoDays = (settings: Record<string, unknown>) =>
  typeof settings.cargoOlderThanDays === 'number' ? settings.cargoOlderThanDays : 30;

const cacheDays = (settings: Record<string, unknown>) =>
  typeof settings.buildCacheDays === 'number' ? settings.buildCacheDays : 30;

/** "npm, pip and Cargo" */
function toolNames(settings: Record<string, unknown>) {
  const names = tools(settings).map((id) => TOOLS.find((tool) => tool.value === id)!.label);
  if (names.length <= 1) return names[0] ?? 'no package manager yet';
  return `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}`;
}

/** Developer cleaning. Its actions appear in Tasks; it adds no screen of its own. */
export const devCleaning: UiModule = {
  id: 'dev-cleaning',
  name: 'Developer cleaning',
  pages: [],
  actions: {
    cleanProjectFolders: {
      fields: [
        {
          key: 'roots',
          type: 'lines',
          label: 'Folders with your projects (one per line, subfolders included)',
          placeholder: 'D:\\Projects',
          suggest: true,
        },
        { key: 'projectTypes', type: 'choices', label: 'Kinds of project (none picked means all)', options: PROJECT_TYPES, optional: true },
        { key: 'alsoOutput', type: 'toggle', label: 'Also dist and build in Node projects (some projects keep files there)', default: false },
        { key: 'alsoVenvs', type: 'toggle', label: 'Also Python virtual environments (.venv)', default: false },
      ],
      phrase: (s) => {
        const list = roots(s);
        return `delete build folders in projects under ${list.length ? list.join(' and ') : 'your project folders'}`;
      },
      detail: (s) => {
        const list = roots(s);
        const where = list.length === 0 ? 'no folder picked yet' : list.length === 1 ? `in ${list[0]}` : `in ${list.length} folders`;
        return `${kinds(s)} ${where}, build folders deleted for good`;
      },
    },
    gradleCleanup: {
      fields: [
        {
          key: 'roots',
          type: 'lines',
          label: 'Folders with your projects: the Gradle versions they use are kept (one per line)',
          placeholder: 'D:\\Projects',
          suggest: true,
        },
        { key: 'buildCacheDays', type: 'days', label: 'Build cache entries unused for', default: 30 },
      ],
      phrase: () => "clear old Gradle versions, Gradle's old build cache and old daemon logs",
      detail: (s) =>
        `Gradle versions no project uses, build cache older than ${cacheDays(s)} days, daemon logs older than 7 days`,
      exact: () => ({
        lines: [
          'Old Gradle versions in .gradle\\wrapper\\dists, and their caches',
          'Build cache entries in .gradle\\caches\\build-cache-1',
          'Daemon logs in .gradle\\daemon',
        ],
        note: 'The newest version, and every version a project in these folders asks for, stays. Nothing is touched while Android Studio or a Gradle daemon is running.',
      }),
    },
    clearPackageCaches: {
      fields: [
        { key: 'tools', type: 'choices', label: 'Package managers', options: TOOLS.map(({ value, label }) => ({ value, label })) },
        {
          key: 'cargoOlderThanDays',
          type: 'days',
          label: 'Cargo: downloaded crates older than',
          default: 30,
          when: (s) => tools(s).includes('cargo'),
        },
      ],
      phrase: (s) => `clear the caches of ${toolNames(s)}`,
      detail: (s) => `${toolNames(s)[0].toUpperCase()}${toolNames(s).slice(1)}, each with its own clean command`,
      exact: (s) => {
        const picked = tools(s);
        if (picked.length === 0) return null;
        const lines = picked.map((id) =>
          id === 'cargo'
            ? `Cargo: delete downloaded crates older than ${cargoDays(s)} days`
            : TOOLS.find((tool) => tool.value === id)!.command,
        );
        const note = picked.includes('dart')
          ? 'Only installed tools run. Dart and Flutter waits for you to look first each time: every project needs flutter pub get afterwards.'
          : 'Only installed tools run. Each one clears what it knows is safe, and projects download what they need again.';
        return { lines, note: picked.includes('cargo') ? `${note} Cargo has no clean command, so Handyman deletes its old downloads itself.` : note };
      },
    },
  },
};
