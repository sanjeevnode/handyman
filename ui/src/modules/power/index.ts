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
    closeEverything: {
      fields: [
        { key: 'wsl', type: 'toggle', label: 'Shut down WSL', default: true },
        { key: 'docker', type: 'toggle', label: 'Stop Docker Desktop', default: true },
        { key: 'gradle', type: 'toggle', label: 'Stop Gradle and Kotlin daemons', default: true },
        { key: 'vpns', type: 'toggle', label: 'Disconnect VPNs, last', default: true },
      ],
      phrase: () => 'close everything',
      detail: (s) => (s.vpns === false ? 'Apps and tools, VPNs stay on' : 'Apps, tools, then VPNs'),
    },
    closeApps: {
      fields: [{ key: 'apps', type: 'lines', label: 'Apps to close, one per line', placeholder: 'slack.exe', suggest: true }],
      phrase: (s) => {
        const apps = Array.isArray(s.apps) ? (s.apps as string[]) : [];
        return apps.length ? `close ${apps.join(', ')}` : 'close the apps you list';
      },
    },
  },
};
