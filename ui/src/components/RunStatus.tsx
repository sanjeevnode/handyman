import { Circle, CircleCheck, CircleX, LoaderCircle, OctagonPause, TriangleAlert } from 'lucide-react';

import type { RunRow } from '@/lib/types';
import { cn } from '@/lib/utils';

/** How a run went, as an icon whose shape and colour both say it. */
export function runLook(run: RunRow | null) {
  if (!run) return { Icon: Circle, className: 'text-muted', word: 'Not run yet' };
  switch (run.outcome) {
    case null:
      return { Icon: LoaderCircle, className: 'text-action-text animate-spin', word: 'Running' };
    case 'done':
      return /skipped|failed/.test(run.summary ?? '')
        ? { Icon: TriangleAlert, className: 'text-warn', word: 'Done, with some left' }
        : { Icon: CircleCheck, className: 'text-action-text', word: 'Done' };
    case 'skipped':
      return { Icon: Circle, className: 'text-muted', word: 'Skipped' };
    case 'stopped':
      return { Icon: OctagonPause, className: 'text-warn', word: 'Stopped' };
    case 'failed':
      return { Icon: CircleX, className: 'text-danger-text', word: 'Failed' };
  }
}

export function RunStatusIcon({ run, className }: { run: RunRow | null; className?: string }) {
  const { Icon, className: colour, word } = runLook(run);
  return <Icon aria-label={word} className={cn('size-4 shrink-0', colour, className)} />;
}
