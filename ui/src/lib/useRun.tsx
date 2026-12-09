import { useCallback, useEffect, useRef, useState } from 'react';

import { Dialog } from '@/components/Dialog';
import { Button } from '@/components/ui/button';
import { api, errorText } from '@/lib/api';
import { size } from '@/lib/format';
import { useNav } from '@/lib/nav';
import type { TaskPlan } from '@/lib/types';

/** What happened when a task was run from a screen, shown on that task's line. */
export type RunNotice = { taskId: number; text: string; error?: boolean };

type Runnable = { id: number; name: string };

/**
 * Runs a task from a screen. The run happens in the background: the screen can be left
 * and the window closed, and a notification says how it went. A run that would end the
 * user's work asks first; one that is much bigger than usual opens Check.
 */
export function useRun(onChanged?: () => void) {
  const { go } = useNav();
  const [starting, setStarting] = useState<Set<number>>(new Set());
  const [asking, setAsking] = useState<{ task: Runnable; plan: TaskPlan } | null>(null);
  const [notice, setNotice] = useState<RunNotice | null>(null);
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  const mark = (id: number, on: boolean) =>
    setStarting((current) => {
      const next = new Set(current);
      if (on) next.add(id);
      else next.delete(id);
      return next;
    });

  const run = useCallback(
    async (task: Runnable, confirmed = false) => {
      setNotice(null);
      mark(task.id, true);
      onChanged?.();
      try {
        const result = await api.run(task.id, { confirmed });
        if (!alive.current) return;
        if (result.result === 'needsPreview') go({ page: 'check', taskId: task.id });
        else if (result.result === 'needsConfirm') setAsking({ task, plan: result.plan });
        else if (result.result === 'recorded') {
          const { run } = result;
          const freed = run.freedBytes > 0 ? ` Freed ${size(run.freedBytes)}.` : '';
          setNotice({ taskId: task.id, text: `${sentence(run.summary ?? 'Done')}${freed}`, error: run.outcome === 'failed' });
        }
      } catch (error) {
        if (alive.current) setNotice({ taskId: task.id, text: errorText(error), error: true });
      } finally {
        if (alive.current) {
          mark(task.id, false);
          onChanged?.();
        }
      }
    },
    [go, onChanged],
  );

  const dialog = asking && (
    <Dialog
      title={`Run "${asking.task.name}" now?`}
      onClose={() => setAsking(null)}
      actions={
        <>
          <Button onClick={() => setAsking(null)}>Cancel</Button>
          <Button
            variant="danger"
            onClick={() => {
              const task = asking.task;
              setAsking(null);
              void run(task, true);
            }}
          >
            {asking.plan.steps.map((step) => step.name).join(', then ')}
          </Button>
        </>
      }
    >
      This ends what you're working on. Save anything that's open first.
    </Dialog>
  );

  return { run, starting, notice, dialog };
}

/** A summary as a sentence, with one full stop. */
export function sentence(text: string | null) {
  if (!text) return '';
  return /[.!?]$/.test(text) ? text : `${text}.`;
}
