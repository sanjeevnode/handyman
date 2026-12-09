import type { Field, UiModule } from '../types';

const KINDS = [
  { value: 'images', label: 'Images' },
  { value: 'documents', label: 'Documents' },
  { value: 'archives', label: 'Archives' },
  { value: 'installers', label: 'Installers' },
  { value: 'videos', label: 'Videos' },
  { value: 'audio', label: 'Audio' },
  { value: 'code', label: 'Code' },
];

/** The settings every sorting action shares: the type folders, and the user's own rules first. */
const SORTING: Field[] = [
  {
    key: 'kinds',
    type: 'choices',
    label: 'Sort into these type folders (none picked means all)',
    options: KINDS,
    optional: true,
  },
  {
    key: 'rules',
    type: 'lines',
    label: 'Your own rules, one per line: words in the name = folder. They come first.',
    placeholder: 'invoice = Documents\\Invoices',
    optional: true,
  },
];

function ruleCount(settings: Record<string, unknown>) {
  return Array.isArray(settings.rules) ? (settings.rules as string[]).filter((rule) => rule.trim()).length : 0;
}

/** "Images and Documents folders", or "Type folders" when all are picked. */
function folders(settings: Record<string, unknown>) {
  const picked = Array.isArray(settings.kinds)
    ? (settings.kinds as string[]).map((id) => KINDS.find((kind) => kind.value === id)?.label ?? id)
    : [];
  if (picked.length === 0 || picked.length === KINDS.length) return 'Type folders';
  if (picked.length === 1) return `${picked[0]} folder`;
  if (picked.length <= 3) return `${picked.slice(0, -1).join(', ')} and ${picked[picked.length - 1]} folders`;
  return `${picked.slice(0, 2).join(', ')} and ${picked.length - 2} more folders`;
}

function sortingDetail(settings: Record<string, unknown>) {
  const count = ruleCount(settings);
  const own = count === 0 ? '' : count === 1 ? ', your rule first' : `, your ${count} rules first`;
  return `${folders(settings)}${own}`;
}

function folder(settings: Record<string, unknown>) {
  return typeof settings.folder === 'string' ? settings.folder.trim() : '';
}

/** Organising. Its actions appear in Tasks; it adds no screen of its own. */
export const organising: UiModule = {
  id: 'organising',
  name: 'Organising',
  pages: [],
  actions: {
    organiseDownloads: {
      fields: SORTING,
      phrase: () => 'sort Downloads into folders by type',
      detail: sortingDetail,
    },
    organiseDesktop: {
      fields: SORTING,
      phrase: () => 'sort the Desktop into folders by type',
      detail: (s) => `${sortingDetail(s)}, shortcuts stay`,
    },
    organiseFolder: {
      fields: [{ key: 'folder', type: 'text', label: 'Folder to organise', placeholder: 'D:\\Scans', mono: true }, ...SORTING],
      phrase: (s) => `sort ${folder(s) || 'a folder'} into folders by type`,
      detail: (s) => (folder(s) ? sortingDetail(s) : 'No folder picked yet'),
    },
    sortScreenshotsByMonth: {
      fields: [
        {
          key: 'leaveThisMonth',
          type: 'toggle',
          label: "Leave this month's screenshots where they are, so the newest are easy to find",
          default: true,
        },
      ],
      phrase: () => 'sort screenshots into month folders',
      detail: (s) => (s.leaveThisMonth === false ? 'Every screenshot into its month folder' : "Earlier months into folders, this month's stay"),
    },
  },
};
