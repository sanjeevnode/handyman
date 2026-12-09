import { TriangleAlert } from 'lucide-react';
import { useState } from 'react';

import { Dialog } from '@/components/Dialog';
import { Button } from '@/components/ui/button';
import { api, errorText } from '@/lib/api';
import { when } from '@/lib/format';
import type { BackupView, Restored } from '@/lib/types';

const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/**
 * What restoring a backup would do, before it does it: the tasks it brings back, which
 * come back off or changed and why, and what is left out. What is here now is saved first.
 */
export function RestoreDialog({ view, onClose, onDone }: { view: BackupView; onClose: () => void; onDone: (restored: Restored) => void }) {
  const [restoring, setRestoring] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const { plan } = view;

  async function restore() {
    setRestoring(true);
    setProblem(null);
    try {
      onDone(await api.files.restore(view.path, view.fingerprint));
    } catch (error) {
      setProblem(errorText(error));
      setRestoring(false);
    }
  }

  return (
    <Dialog
      wide
      title="Restore this backup?"
      onClose={onClose}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="main" disabled={restoring} onClick={() => void restore()}>
            {restoring ? 'Restoring…' : 'Replace and restore'}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <p className="m-0">
          Made with Handyman {plan.madeWith}, {when(plan.madeAt).replace(/^[A-Z]/, (c) => c.toLowerCase())}. It replaces your{' '}
          {count(plan.tasksNow, 'task', 'tasks')} and settings with its {count(plan.tasks.length, 'task', 'tasks')} and{' '}
          {count(plan.settings, 'setting', 'settings')}. What you have now is saved first, so you can go back to it.
        </p>

        <ul className="m-0 flex list-none flex-col border-y border-line p-0" aria-label="Tasks in the backup">
          {plan.tasks.map((task, index) => (
            <li key={index} className="flex items-start gap-4 border-b border-line py-2 last:border-b-0">
              <span className="flex min-w-0 flex-1 flex-col">
                <span className="text-ink">{task.name}</span>
                {task.note && <span className="text-caption text-warn">{task.note}</span>}
              </span>
              <span className="shrink-0 text-caption text-muted">{task.enabled ? 'On' : 'Off'}</span>
            </li>
          ))}
          {plan.tasks.length === 0 && <li className="py-2 text-muted">No tasks</li>}
        </ul>

        {plan.leftOut.map((why) => (
          <p key={why} className="m-0 flex items-start gap-2 text-warn">
            <TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden /> Left out: {why}
          </p>
        ))}

        <p className="m-0 text-caption text-muted">
          Activity stays as it is. Whether Handyman starts with Windows is set on each PC, so it doesn't change.
        </p>
        <p data-selectable className="m-0 font-mono text-caption break-all text-muted">
          {view.path}
        </p>
        {problem && <p className="m-0 text-danger-text">{problem}</p>}
      </div>
    </Dialog>
  );
}
