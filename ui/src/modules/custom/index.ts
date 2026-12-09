import type { UiModule } from '../types';

/** Custom tasks. Its actions appear in Tasks; it adds no screen of its own. */
export const custom: UiModule = {
  id: 'custom',
  name: 'Custom tasks',
  pages: [],
  actions: {
    runCommand: {
      fields: [
        {
          key: 'shell',
          type: 'choice',
          label: 'Run with',
          default: 'powerShell',
          options: [
            { value: 'powerShell', label: 'PowerShell' },
            { value: 'commandPrompt', label: 'Command Prompt' },
            { value: 'program', label: 'A program, with no shell' },
          ],
        },
        { key: 'command', type: 'text', label: 'Command', placeholder: 'robocopy C:\\Notes D:\\Backup /MIR', mono: true },
        { key: 'workingFolder', type: 'text', label: 'Start in folder', placeholder: 'C:\\Users\\you', optional: true, mono: true },
        { key: 'timeLimitSeconds', type: 'number', label: 'Stop it after', suffix: 'seconds', min: 1, max: 86400, default: 300, optional: true },
      ],
      phrase: (s) => (typeof s.command === 'string' && s.command ? `run ${s.command}` : 'run a command'),
    },
  },
};
