import { Lock, LogOut, Moon, MoonStar, Power, RotateCcw, SquareX, Timer, type LucideIcon } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';

import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { api, errorText, onEvent } from '@/lib/api';
import { clockTime } from '@/lib/format';

const ICONS: Record<string, LucideIcon> = {
  shutDown: Power,
  restart: RotateCcw,
  signOut: LogOut,
  sleep: Moon,
  hibernate: MoonStar,
  lock: Lock,
  closeEverything: SquareX,
};

/** These ask in the confirmation box before they run. */
const ASKS = new Set(['shutDown', 'restart', 'signOut', 'closeEverything']);

/**
 * Home's power buttons, and the shutdown timer. Nothing shows while the Power and apps
 * module is off.
 */
export function PowerActions() {
  const [actions, setActions] = useState<[string, string][] | null>(null);
  const [timer, setTimer] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  const fail = (error: unknown) => setProblem(errorText(error));
  const loadTimer = useCallback(() => {
    api.timer.get().then((at) => setTimer(at?.at ?? null), fail);
  }, []);

  useEffect(() => {
    api.power.list().then(setActions, fail);
    loadTimer();
    return onEvent('timer-changed', loadTimer);
  }, [loadTimer]);

  if (!actions?.length) return null;

  const run = (kind: string) => {
    setProblem(null);
    api.power.run(kind).catch(fail);
  };

  return (
    <section className="flex flex-col gap-2">
      <div className="flex items-end gap-4">
        <div className="flex min-w-0 flex-1 flex-col">
          <h2 className="m-0 text-body font-semibold">Power and apps</h2>
          <p className="m-0 text-caption text-muted">Shut down, restart, sign out and Close everything ask first</p>
        </div>
      </div>
      <Card className="flex flex-col">
        <div className="flex flex-wrap gap-2 p-4">
          {actions
            .filter(([kind]) => kind !== 'closeApps')
            .map(([kind, name]) => {
              const Icon = ICONS[kind] ?? Power;
              return (
                <Button key={kind} onClick={() => run(kind)}>
                  <Icon className="text-soft" strokeWidth={1.5} aria-hidden />
                  {ASKS.has(kind) ? `${name}…` : name}
                </Button>
              );
            })}
        </div>
        <div className="flex min-h-14 items-center gap-3 border-t border-line px-4 py-3">
          <Timer className="size-5 shrink-0 text-soft" strokeWidth={1.5} aria-hidden />
          <div className="flex min-w-0 flex-1 flex-col">
            <span className="text-ink">
              {timer ? (
                <>
                  Shuts down at <span className="tabular-nums">{clockTime(timer)}</span>
                </>
              ) : (
                'Shutdown timer'
              )}
            </span>
            <span className="text-caption text-muted">
              {timer ? 'A minute before, a box lets you snooze or cancel it' : 'Shut down in an hour, or at a time you pick'}
            </span>
          </div>
          {timer ? (
            <Button size="sm" onClick={() => api.timer.cancel().then(loadTimer, fail)}>
              Cancel the timer
            </Button>
          ) : (
            <div className="flex gap-2">
              <Button size="sm" onClick={() => api.timer.set({ minutes: 60 }).then(loadTimer, fail)}>
                In 1 hour
              </Button>
              <Button size="sm" variant="quiet" onClick={() => api.quick.run('timer').catch(fail)}>
                Other time…
              </Button>
            </div>
          )}
        </div>
        {problem && <p className="m-0 border-t border-line px-4 py-3 text-caption text-danger-text">{problem}</p>}
      </Card>
    </section>
  );
}
