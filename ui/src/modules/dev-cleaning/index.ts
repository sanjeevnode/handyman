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

/** Developer cleaning. Its actions appear in Tasks; it adds no screen of its own. */
export const devCleaning: UiModule = {
  id: 'dev-cleaning',
  name: 'Developer cleaning',
  pages: [],
  actions: {
    cleanProjectFolders: {
      fields: [
        { key: 'roots', type: 'lines', label: 'Folders with your projects', placeholder: 'D:\\Projects' },
        { key: 'projectTypes', type: 'choices', label: 'Kinds of project (none picked means all)', options: PROJECT_TYPES, optional: true },
      ],
      phrase: (s) => {
        const roots = Array.isArray(s.roots) ? (s.roots as string[]) : [];
        return `delete build folders in projects under ${roots.length ? roots.join(' and ') : 'your project folders'}`;
      },
    },
  },
};
