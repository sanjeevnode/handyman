import type { Settings, UiModule } from '../types';

const SHELLS: Record<string, string> = {
  powerShell: 'PowerShell',
  commandPrompt: 'Command Prompt',
  program: 'the program itself',
};

const text = (settings: Settings, key: string) => (typeof settings[key] === 'string' ? (settings[key] as string).trim() : '');
const isProgram = (settings: Settings) => settings.shell === 'program';

/** "10 minutes", "1 hour", "1 hour 30 minutes". */
function minutes(settings: Settings) {
  const total =
    typeof settings.timeLimitMinutes === 'number'
      ? settings.timeLimitMinutes
      : typeof settings.timeLimitSeconds === 'number'
        ? Math.max(1, Math.round(settings.timeLimitSeconds / 60))
        : 10;
  const hours = Math.floor(total / 60);
  const left = total % 60;
  const words = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`;
  if (hours === 0) return words(left, 'minute');
  return left === 0 ? words(hours, 'hour') : `${words(hours, 'hour')} ${words(left, 'minute')}`;
}

/** The command line as typed, with a program's arguments after it. */
function commandLine(settings: Settings) {
  const command = text(settings, 'command');
  if (!command) return '';
  const args = isProgram(settings) ? text(settings, 'arguments') : '';
  if (!args) return command;
  return `${/\s/.test(command) && !command.startsWith('"') ? `"${command}"` : command} ${args}`;
}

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
        {
          key: 'command',
          type: 'text',
          label: (s) => (isProgram(s) ? 'Program' : 'Command'),
          placeholder: (s) => (isProgram(s) ? 'C:\\Tools\\backup.exe' : 'robocopy C:\\Notes D:\\Backup /MIR'),
          browse: (s) => (isProgram(s) ? 'file' : undefined),
          mono: true,
        },
        {
          key: 'arguments',
          type: 'text',
          label: 'Arguments',
          placeholder: '--quiet "D:\\Backup"',
          optional: true,
          mono: true,
          when: isProgram,
        },
        {
          key: 'workingFolder',
          type: 'text',
          label: 'Start in folder',
          placeholder: 'Your own folder, %USERPROFILE%',
          optional: true,
          mono: true,
          browse: 'folder',
        },
        { key: 'timeLimitMinutes', type: 'number', label: 'Stop it after', suffix: 'minutes', min: 1, max: 1440, default: 10 },
        { key: 'visible', type: 'toggle', label: "Show its window while it runs. Its output isn't kept then.", default: false },
      ],
      phrase: (s) => (text(s, 'command') ? `run ${commandLine(s)}` : 'run a command'),
      detail: (s) => `${SHELLS[String(s.shell)] ?? 'PowerShell'}, stopped after ${minutes(s)}`,
      exact: (s) => {
        const line = commandLine(s);
        if (!line) return null;
        const folder = text(s, 'workingFolder') || 'your own folder';
        const how = isProgram(s) ? 'Started directly' : `In ${SHELLS[String(s.shell)] ?? 'PowerShell'}`;
        const output = s.visible === true ? 'in its own window' : 'with no window; the last 200 lines of output go to Activity';
        return {
          lines: [line],
          note: `${how}, from ${folder}, ${output}. Stopped if it is still going after ${minutes(s)}. An exit code other than 0 marks the run as failed.`,
        };
      },
    },
  },
};
