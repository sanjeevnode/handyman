import type { UiModule } from '../types';

const days = (settings: Record<string, unknown>, fallback: number) =>
  typeof settings.olderThanDays === 'number' ? settings.olderThanDays : fallback;

/** Cleaning. Its actions appear in Tasks; it adds no screen of its own. */
export const cleaning: UiModule = {
  id: 'cleaning',
  name: 'Cleaning',
  pages: [],
  actions: {
    clearTemp: {
      fields: [{ key: 'olderThanDays', type: 'days', label: 'Only files older than', default: 2 }],
      phrase: (s) => `clear the Temp folder (files older than ${days(s, 2)} days)`,
    },
    clearWindowsTemp: {
      fields: [{ key: 'olderThanDays', type: 'days', label: 'Only files older than', default: 7 }],
      phrase: (s) => `clear the Windows Temp folder (files older than ${days(s, 7)} days)`,
    },
    emptyRecycleBin: {
      fields: [
        { key: 'olderThanDays', type: 'days', label: 'Only things deleted more than', default: 30, optional: true },
      ],
      phrase: (s) =>
        typeof s.olderThanDays === 'number'
          ? `empty the Recycle Bin of things deleted more than ${s.olderThanDays} days ago`
          : 'empty the Recycle Bin',
    },
    clearOldScreenshots: {
      fields: [
        { key: 'olderThanDays', type: 'days', label: 'Screenshots older than', default: 30 },
        {
          key: 'folders',
          type: 'lines',
          label: 'Other screenshot folders, besides Pictures\\Screenshots (one per line)',
          placeholder: 'D:\\ShareX\\Screenshots',
          optional: true,
        },
      ],
      phrase: (s) =>
        `send screenshots older than ${days(s, 30)} days to the Recycle Bin (renamed ones stay)`,
    },
    clearOldDownloads: {
      fields: [
        { key: 'olderThanDays', type: 'days', label: 'Files older than', default: 30 },
        {
          key: 'types',
          type: 'choices',
          label: 'Kinds of file',
          options: [
            { value: 'installers', label: 'Installers' },
            { value: 'archives', label: 'Zip and other archives' },
            { value: 'diskImages', label: 'Disk images' },
            { value: 'torrents', label: 'Torrents' },
          ],
        },
      ],
      phrase: (s) => `send Downloads older than ${days(s, 30)} days to the Recycle Bin`,
    },
  },
};
