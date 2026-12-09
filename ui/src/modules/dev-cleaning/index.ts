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
  },
};
