import { Terminal } from 'lucide-react';

import type { UiModule } from '../types';
import { SshPage } from './SshPage';

/** SSH helpers. Adds the SSH screen. */
export const ssh: UiModule = {
  id: 'ssh',
  name: 'SSH helpers',
  pages: [{ id: 'ssh', label: 'SSH', icon: Terminal, Component: SshPage }],
};
