import { MemoryStick } from 'lucide-react';

import type { UiModule } from '../types';
import { MemoryPage } from './MemoryPage';

/** Power and apps. Adds the Free up memory screen; its actions appear in Tasks, on Home and in the tray. */
export const power: UiModule = {
  id: 'power',
  name: 'Power and apps',
  pages: [{ id: 'memory', label: 'Memory', icon: MemoryStick, Component: MemoryPage }],
};
