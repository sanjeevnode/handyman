import type { Condition, Schedule, Trigger, Weekday } from '@/lib/types';

/** A size in plain units: "1.2 GB", "340 MB". */
export function size(bytes: number): string {
  const units = ['bytes', 'KB', 'MB', 'GB', 'TB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  if (unit === 0) return `${bytes} bytes`;
  return `${value < 10 ? value.toFixed(1) : Math.round(value)} ${units[unit]}`;
}

const DAY_NAMES: Record<Weekday, [string, string]> = {
  mon: ['Monday', 'Mondays'],
  tue: ['Tuesday', 'Tuesdays'],
  wed: ['Wednesday', 'Wednesdays'],
  thu: ['Thursday', 'Thursdays'],
  fri: ['Friday', 'Fridays'],
  sat: ['Saturday', 'Saturdays'],
  sun: ['Sunday', 'Sundays'],
};
export const SHORT_DAY: Record<Weekday, string> = {
  mon: 'Mon',
  tue: 'Tue',
  wed: 'Wed',
  thu: 'Thu',
  fri: 'Fri',
  sat: 'Sat',
  sun: 'Sun',
};

/** "a, b and c" */
export function list(items: string[]): string {
  if (items.length <= 1) return items[0] ?? '';
  return `${items.slice(0, -1).join(', ')} and ${items[items.length - 1]}`;
}

function scheduleText(s: Schedule): string {
  if (s.repeat === 'daily') return `Every day at ${s.time}`;
  if (s.repeat === 'weekly') {
    const weekdays: Weekday[] = ['mon', 'tue', 'wed', 'thu', 'fri'];
    if (s.days.length === 5 && weekdays.every((d) => s.days.includes(d))) return `Weekdays at ${s.time}`;
    if (s.days.length === 7) return `Every day at ${s.time}`;
    return `${list(s.days.map((d) => DAY_NAMES[d][1]))} at ${s.time}`;
  }
  const first = s.days[0];
  return first ? `First ${DAY_NAMES[first][0]} of the month at ${s.time}` : `On the 1st of each month at ${s.time}`;
}

/** Where a move goes, short: "Videos" when it stays under the same folder, else the full folder. */
export function moveTarget(from: string | null, to: string): string {
  const cut = (path: string): [string, string] => {
    const at = Math.max(path.lastIndexOf('\\'), path.lastIndexOf('/'));
    return at < 0 ? ['', path] : [path.slice(0, at + 1), path.slice(at + 1)];
  };
  const [source, fromName] = cut(from ?? '');
  const [target, name] = cut(to);
  const folder = target.replace(/[\\/]$/, '');
  const inside = source && target.toLowerCase().startsWith(source.toLowerCase()) ? folder.slice(source.length) : folder;
  return name && name !== fromName ? `${inside}, as ${name}` : inside;
}

/** The last part of a folder path, as Explorer names it: "Downloads" for C:\Users\you\Downloads. */
export function folderName(path: string): string {
  const parts = path.trim().split(/[\\/]+/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

/** What starts a task, in plain words: "Sundays at 21:00". */
export function triggerText(trigger: Trigger): string {
  switch (trigger.type) {
    case 'button':
      return 'When you click it';
    case 'startup':
      return 'When the PC starts';
    case 'schedule':
      return scheduleText(trigger);
    case 'newFile':
      return `When a new file arrives in ${folderName(trigger.folder)}`;
    case 'shortcut':
      return trigger.keys.trim() ? `With ${trigger.keys.trim()}` : 'With a keyboard shortcut';
  }
}

/** A condition as the end of "…, if …". */
export function conditionText(condition: Condition): string {
  switch (condition.type) {
    case 'pluggedIn':
      return "it's plugged in";
    case 'idleFor':
      return `you haven't used the PC for ${condition.minutes} minutes`;
    case 'freeSpaceBelow':
      return `${condition.drive} has less than ${condition.gb} GB free`;
    case 'projectNotChangedFor':
      return `the project hasn't changed for ${condition.days} days`;
  }
}

/** "Sundays at 21:00, if it's plugged in" */
export function whenText(triggers: Trigger[], conditions: Condition[]): string {
  const when = triggers.map(triggerText).join(', or ');
  if (conditions.length === 0) return when;
  return `${when}, if ${list(conditions.map(conditionText))}`;
}

const dayFormat = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'long' });
const timeFormat = new Intl.DateTimeFormat('en-GB', { hour: '2-digit', minute: '2-digit' });

/** A time of day as the rest of Handyman writes it: "21:30". */
export function clockTime(text: string): string {
  return timeFormat.format(new Date(text));
}
const weekdayFormat = new Intl.DateTimeFormat('en-GB', { weekday: 'long' });

function startOfDay(date: Date): number {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
}

/** "Today at 09:12", "Yesterday at 23:30", "Sunday at 21:00", "7 December at 08:00". */
export function when(text: string, now = new Date()): string {
  const date = new Date(text);
  const days = Math.round((startOfDay(now) - startOfDay(date)) / 86_400_000);
  const time = timeFormat.format(date);
  if (days === 0) return `Today at ${time}`;
  if (days === 1) return `Yesterday at ${time}`;
  if (days === -1) return `Tomorrow at ${time}`;
  if (days > 1 && days < 7) return `${weekdayFormat.format(date)} at ${time}`;
  if (days < -1 && days > -7) return `${weekdayFormat.format(date)} at ${time}`;
  return `${dayFormat.format(date)} at ${time}`;
}

/** The heading for a day in the activity list: "Today", "Yesterday", "Monday 7 December". */
export function dayHeading(text: string, now = new Date()): string {
  const date = new Date(text);
  const days = Math.round((startOfDay(now) - startOfDay(date)) / 86_400_000);
  if (days === 0) return 'Today';
  if (days === 1) return 'Yesterday';
  return `${weekdayFormat.format(date)} ${dayFormat.format(date)}`;
}

/** "41 days", "7 months" */
export function age(text: string, now = new Date()): string {
  const days = Math.floor((now.getTime() - new Date(text).getTime()) / 86_400_000);
  if (days < 1) return 'less than a day';
  if (days === 1) return '1 day';
  if (days < 60) return `${days} days`;
  const months = Math.floor(days / 30);
  if (months < 24) return `${months} months`;
  return `${Math.floor(days / 365)} years`;
}

export const STARTED_BY: Record<string, string> = {
  button: 'You ran it',
  startup: 'PC started',
  schedule: 'On schedule',
  newFile: 'New file',
  shortcut: 'Keyboard shortcut',
  icon: 'Shortcut icon',
  timer: 'Shutdown timer',
};
