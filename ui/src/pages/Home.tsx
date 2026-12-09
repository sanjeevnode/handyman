import { CircleCheck, Circle } from 'lucide-react';
import { useEffect, useState } from 'react';

import { Card } from '@/components/ui/card';
import { getAppInfo, inApp, type AppInfo } from '@/lib/tauri';

function greeting(now = new Date()) {
  const hour = now.getHours();
  if (hour < 12) return 'Good morning';
  if (hour < 18) return 'Good afternoon';
  return 'Good evening';
}

/** What this build can already do, and what comes next, so a test build explains itself. */
const STEPS = [
  { done: true, text: 'Lives in the tray. Closing the window keeps it running; Quit is in the tray menu.' },
  { done: true, text: 'Can start with Windows. Turn it on in Settings.' },
  { done: true, text: 'Keeps its own database for tasks, runs and the activity log.' },
  { done: true, text: "Built from seven modules. Turn off the ones you don't need in Settings." },
  {
    done: true,
    text: 'Tasks: make one in Tasks with a When, an If and a Do. Schedules, startup, catch-up after the PC was off, Stop, previews and the activity log all work.',
  },
  {
    done: true,
    text: 'Cleaning: clear the Temp folder, empty the Recycle Bin, and send old screenshots and old Downloads to the Recycle Bin. Every safety rule applies, and you can add folders to a never-touch list in Settings.',
  },
  { done: false, text: 'Next: developer cleaning, which clears build folders in projects you haven\'t touched for a while.' },
];

export function Home() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    getAppInfo().then(setInfo, (err: unknown) => setError(String(err)));
  }, []);

  return (
    <div className="flex flex-col gap-6">
      <header className="flex flex-col gap-1">
        <h1 className="m-0 font-display text-title">{greeting()}</h1>
        <p className="m-0 text-muted">Cleaning works now. Developer cleaning comes next.</p>
      </header>

      <Card className="flex flex-col gap-3 p-4">
        <h2 className="m-0 text-subtitle">What works in this build</h2>
        <ul className="m-0 flex list-none flex-col gap-2 p-0">
          {STEPS.map(({ done, text }) => (
            <li key={text} className="flex items-start gap-2.5">
              {done ? (
                <CircleCheck size={18} className="mt-px shrink-0 text-action-text" aria-label="Done" />
              ) : (
                <Circle size={18} className="mt-px shrink-0 text-muted" aria-label="Not yet" />
              )}
              <span className={done ? 'text-ink' : 'text-muted'}>{text}</span>
            </li>
          ))}
        </ul>
      </Card>

      <Card className="grid grid-cols-[repeat(auto-fit,minmax(180px,1fr))] gap-4 p-4">
        <Fact label="Version" value={info?.version ?? (inApp ? '…' : 'Browser preview')} />
        <Fact label="Saved tasks" value={info ? String(info.taskCount) : '–'} />
        <Fact label="Database schema" value={info ? `Version ${info.schemaVersion}` : '–'} />
        {error && <p className="col-span-full m-0 text-danger-text">Couldn't read the app's details: {error}</p>}
      </Card>
    </div>
  );
}

function Fact({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex flex-col">
      <span className="text-caption text-muted">{label}</span>
      <span className="font-display text-subtitle">{value}</span>
    </div>
  );
}
