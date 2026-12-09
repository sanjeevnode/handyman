import { MemoryStick } from 'lucide-react';

import type { Field, UiModule } from '../types';
import { MemoryPage } from './MemoryPage';

const FIRST: Field[] = [
  { key: 'cleanUpFirst', type: 'toggle', label: 'Clean up first', default: true },
  { key: 'closeEverythingFirst', type: 'toggle', label: 'Close everything first', default: true },
];

const powerOff = (verb: string) => (s: Record<string, unknown>) => {
  const first = [s.cleanUpFirst !== false && 'clean up', s.closeEverythingFirst !== false && 'close everything'].filter(Boolean);
  return first.length ? `${first.join(' and ')}, then ${verb}` : verb;
};

/** Power and apps. Adds the Free up memory screen; its actions appear in Tasks, on Home and in the tray. */
export const power: UiModule = {
  id: 'power',
  name: 'Power and apps',
  pages: [{ id: 'memory', label: 'Memory', icon: MemoryStick, Component: MemoryPage }],
  actions: {
    shutDown: { fields: FIRST, phrase: powerOff('shut down') },
    restart: { fields: FIRST, phrase: powerOff('restart') },
    signOut: { fields: FIRST, phrase: powerOff('sign out') },
    sleep: { fields: [], phrase: () => 'put the PC to sleep' },
    hibernate: { fields: [], phrase: () => 'hibernate' },
    lock: { fields: [], phrase: () => 'lock the PC' },
    closeEverything: { fields: [], phrase: () => 'close everything' },
    shutdownTimer: {
      fields: [{ key: 'minutes', type: 'number', label: 'Shut down after', suffix: 'minutes', min: 1, max: 1440, default: 60 }],
      phrase: (s) => `shut down after ${typeof s.minutes === 'number' ? s.minutes : 60} minutes`,
    },
    closeApps: {
      fields: [{ key: 'apps', type: 'lines', label: 'Apps to close, one per line', placeholder: 'Teams' }],
      phrase: (s) => {
        const apps = Array.isArray(s.apps) ? (s.apps as string[]) : [];
        return apps.length ? `close ${apps.join(', ')}` : 'close the apps you list';
      },
    },
  },
};
