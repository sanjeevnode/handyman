import { CirclePause } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';

import { MenuButton } from '@/components/Menu';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { api, errorText, onEvent } from '@/lib/api';
import { clockTime } from '@/lib/format';
import type { PauseView } from '@/lib/types';

/** Whether tasks are paused, kept up to date. */
export function usePause() {
  const [pause, setPause] = useState<PauseView | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const load = useCallback(() => {
    api.pause.get().then(setPause, (error) => setProblem(errorText(error)));
  }, []);
  useEffect(() => {
    load();
    return onEvent('pause-changed', load);
  }, [load]);
  const set = (how: 'hour' | 'restart' | 'turnedOn' | 'off') => {
    setProblem(null);
    api.pause.set(how).then(setPause, (error) => setProblem(errorText(error)));
  };
  return { pause, set, problem };
}

/** How long tasks are paused, in words. */
export function pausedFor(pause: PauseView) {
  if (pause.how === 'hour' && pause.until) return `until ${clockTime(pause.until)}`;
  if (pause.how === 'restart') return 'until Handyman restarts';
  return 'until you turn them back on';
}

/** The line at the top of Home and Tasks while tasks are paused. */
export function PauseBanner({ pause, onResume }: { pause: PauseView | null; onResume: () => void }) {
  if (!pause?.how) return null;
  return (
    <Card className="flex items-center gap-3 px-4 py-3">
      <CirclePause className="size-5 shrink-0 text-soft" strokeWidth={1.5} aria-hidden />
      <div className="flex min-w-0 flex-1 flex-col">
        <span className="text-ink">Tasks are paused {pausedFor(pause)}</span>
        <span className="text-caption text-muted">
          Schedules, startup and new-file runs wait. Shortcuts and Run still work.
        </span>
      </div>
      <Button onClick={onResume}>Turn back on</Button>
    </Card>
  );
}

/** "Pause all tasks" with how long. */
export function PauseMenu({ onPause }: { onPause: (how: 'hour' | 'restart' | 'turnedOn') => void }) {
  return (
    <MenuButton
      label="Pause tasks"
      items={[
        { label: 'For 1 hour', onSelect: () => onPause('hour') },
        { label: 'Until Handyman restarts', onSelect: () => onPause('restart') },
        { label: 'Until I turn them back on', onSelect: () => onPause('turnedOn') },
      ]}
    />
  );
}
