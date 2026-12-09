import { LoaderCircle } from 'lucide-react';
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';

import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { api, errorText, onEvent } from '@/lib/api';
import { list } from '@/lib/format';
import type { Asking, StuckAnswer, Ticks } from '@/lib/types';
import { KeyHint, SmallWindow } from '@/windows/SmallWindow';

/** Words for the run being asked about, by its main action. */
const WORDS: Record<string, { now: string; doing: string }> = {
  shutDown: { now: 'Shut down now', doing: 'Shutting down' },
  restart: { now: 'Restart now', doing: 'Restarting' },
  signOut: { now: 'Sign out now', doing: 'Signing out' },
  closeEverything: { now: 'Close everything now', doing: 'Closing everything' },
  closeApps: { now: 'Close them now', doing: 'Closing apps' },
};

function wordsFor(asking: Asking) {
  return WORDS[asking.kind] ?? { now: 'Run it now', doing: `Running ${asking.taskName}` };
}

/** Seconds until `at`, ticking. Null without a time. */
function useSecondsLeft(at: string | null): number | null {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!at) return;
    const timer = setInterval(() => setNow(Date.now()), 200);
    return () => clearInterval(timer);
  }, [at]);
  if (!at) return null;
  return Math.max(0, Math.ceil((new Date(at).getTime() - now) / 1000));
}

/** "0:52" */
function clock(seconds: number) {
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}

/** "Chrome, Teams and 3 more" */
function some(names: string[], shown = 3) {
  if (names.length <= shown + 1) return list(names);
  return `${names.slice(0, shown).join(', ')} and ${names.length - shown} more`;
}

/**
 * The confirmation box: its own small window on top of everything. It asks before a run
 * ends the user's work, counts down runs nobody started just now, and shows the run until
 * the PC goes off.
 */
export function ConfirmBox() {
  const [asking, setAsking] = useState<Asking | null | undefined>(undefined);
  const [ticks, setTicks] = useState<Ticks | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const shownId = useRef<number | null>(null);

  const load = useCallback(() => {
    api.confirm.state().then(
      (next) => {
        setAsking(next);
        // A new question starts from its own ticks; an update of the same one keeps the user's.
        if (next && next.id !== shownId.current) {
          shownId.current = next.id;
          setTicks(next.ticks);
        }
      },
      (error) => setProblem(errorText(error)),
    );
  }, []);

  useEffect(() => {
    load();
    return onEvent('confirm-changed', load);
  }, [load]);

  const answer = useCallback(
    (call: () => Promise<unknown>) => {
      setProblem(null);
      call().then(load, (error) => setProblem(errorText(error)));
    },
    [load],
  );

  const yes = useCallback(() => asking && answer(() => api.confirm.yes(asking.id, ticks)), [answer, asking, ticks]);
  const no = useCallback(() => asking && answer(() => api.confirm.no(asking.id)), [answer, asking]);
  const cancel = useCallback(() => answer(() => api.confirm.cancel()), [answer]);
  const snooze = () => asking && answer(() => api.confirm.snooze(asking.id));
  const stuck = (choice: StuckAnswer) => answer(() => api.confirm.stuck(choice));

  // Enter says yes and Escape says no while it asks; Escape cancels while it runs.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!asking) return;
      if (event.key === 'Escape') {
        event.preventDefault();
        if (asking.stage === 'ask' || asking.stage === 'countdown') no();
        else if (asking.stage === 'working' || asking.stage === 'lastChance') cancel();
      } else if (event.key === 'Enter' && !(event.target instanceof HTMLButtonElement)) {
        if (asking.stage === 'ask' || asking.stage === 'countdown') {
          event.preventDefault();
          yes();
        }
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [asking, cancel, no, yes]);

  if (!asking) {
    return (
      <SmallWindow label="Handyman">
        <div className="flex flex-1 items-center justify-center p-6 text-soft">{asking === null && 'Nothing to answer'}</div>
      </SmallWindow>
    );
  }

  const words = wordsFor(asking);
  const error = problem && <p className="m-0 text-caption text-danger-text">{problem}</p>;

  switch (asking.stage) {
    case 'ask':
      return (
        <SmallWindow
          label={asking.title}
          footer={
            <>
              <div className="flex flex-1 items-center gap-4">
                <KeyHint keys="Enter">yes</KeyHint>
                <KeyHint keys="Esc">no</KeyHint>
              </div>
              <Button onClick={no}>No</Button>
              <Button variant="main" autoFocus onClick={yes}>
                {asking.title.replace(/\?$/, '')}
              </Button>
            </>
          }
        >
          <div className="flex flex-col gap-5 overflow-y-auto p-6">
            <h1 className="m-0 font-display text-subtitle">{asking.title}</h1>
            <Plan asking={asking} ticks={ticks} onTicks={setTicks} />
            {error}
          </div>
        </SmallWindow>
      );

    case 'countdown':
      return (
        <Countdown
          asking={asking}
          ticks={ticks}
          onTicks={setTicks}
          words={words}
          onNow={yes}
          onSnooze={snooze}
          onNo={no}
          error={error}
        />
      );

    case 'working':
      return (
        <SmallWindow
          label={words.doing}
          footer={
            <>
              <div className="flex-1">
                <KeyHint keys="Esc">cancel</KeyHint>
              </div>
              <Button onClick={cancel}>Cancel</Button>
            </>
          }
        >
          <div className="flex flex-col gap-3 p-6">
            <h1 className="m-0 font-display text-subtitle">{words.doing}</h1>
            <p className="m-0 flex items-center gap-2 text-soft" aria-live="polite">
              <LoaderCircle className="size-4 shrink-0 animate-spin text-muted" strokeWidth={1.5} aria-hidden />
              {asking.progress}
            </p>
            {error}
          </div>
        </SmallWindow>
      );

    case 'stuck':
      return (
        <SmallWindow
          label="Some apps didn't close"
          footer={
            <>
              <Button variant="quiet" onClick={() => stuck('cancel')}>
                Cancel
              </Button>
              <div className="flex-1" />
              <Button variant="danger" onClick={() => stuck('forceClose')}>
                Force close
              </Button>
              <Button variant="main" autoFocus onClick={() => stuck('wait')}>
                Wait
              </Button>
            </>
          }
        >
          <div className="flex flex-col gap-4 overflow-y-auto p-6">
            <div className="flex flex-col gap-1">
              <h1 className="m-0 font-display text-subtitle">
                {asking.apps.length === 1 ? `${asking.apps[0]} didn't close` : `${asking.apps.length} apps didn't close`}
              </h1>
              <p className="m-0 text-soft">
                They may be asking you to save. Save your work in them and choose Wait, or force them to close and lose what
                isn't saved.
              </p>
            </div>
            {asking.apps.length > 1 && (
              <ul className="m-0 flex list-none flex-col gap-1 p-0">
                {asking.apps.map((app) => (
                  <li key={app} className="text-ink">
                    {app}
                  </li>
                ))}
              </ul>
            )}
            <p className="m-0 text-caption text-muted">With no answer in 2 minutes they stay open and the rest goes on.</p>
            {error}
          </div>
        </SmallWindow>
      );

    case 'lastChance':
      return <LastChance what={asking.what} endsAt={asking.endsAt} onCancel={cancel} error={error} />;
  }
}

/** What a yes will do: the two ticks for shut down, restart and sign out, and the steps of a longer task. */
function Plan({ asking, ticks, onTicks }: { asking: Asking; ticks: Ticks | null; onTicks: (ticks: Ticks) => void }) {
  return (
    <div className="flex flex-col gap-4">
      {asking.steps.length > 1 && (
        <ol className="m-0 flex list-none flex-col gap-1 p-0">
          {asking.steps.map((step, index) => (
            <li key={index} className="flex gap-3 text-soft">
              <span className="w-4 shrink-0 text-right font-mono text-caption leading-5 text-muted tabular-nums">{index + 1}</span>
              <span className="text-ink">{step}</span>
            </li>
          ))}
        </ol>
      )}
      {ticks && (
        <div className="flex flex-col gap-3">
          <Checkbox
            checked={ticks.closeEverythingFirst}
            onCheckedChange={(on) => onTicks({ ...ticks, closeEverythingFirst: on })}
            className="items-start"
          >
            <span className="flex flex-col">
              <span className="text-ink">Close everything first</span>
              <span className="text-caption text-muted">
                {asking.closing.length > 0
                  ? some(asking.closing, 2)
                  : 'Apps, background tools, then VPNs. Nothing is open now'}
              </span>
            </span>
          </Checkbox>
          <Checkbox
            checked={ticks.cleanUpFirst}
            onCheckedChange={(on) => onTicks({ ...ticks, cleanUpFirst: on })}
            className="items-start"
          >
            <span className="flex flex-col">
              <span className="text-ink">Clean up files first</span>
              <span className="text-caption text-muted">Clears the Temp folder of files older than 2 days</span>
            </span>
          </Checkbox>
        </div>
      )}
      {!ticks && asking.steps.length <= 1 && asking.closing.length > 0 && (
        <p className="m-0 text-soft">It closes {some(asking.closing, 4)}.</p>
      )}
    </div>
  );
}

/** A run nobody started just now: it counts down a minute, or waits while the PC is in use. */
function Countdown({
  asking,
  ticks,
  onTicks,
  words,
  onNow,
  onSnooze,
  onNo,
  error,
}: {
  asking: Asking & { stage: 'countdown' };
  ticks: Ticks | null;
  onTicks: (ticks: Ticks) => void;
  words: { now: string; doing: string };
  onNow: () => void;
  onSnooze: () => void;
  onNo: () => void;
  error: ReactNode;
}) {
  const left = useSecondsLeft(asking.endsAt);
  const why = asking.startedBy === 'timer' ? 'The shutdown timer is up' : `${asking.taskName} is due`;

  return (
    <SmallWindow
      label={words.doing}
      footer={
        <>
          <Button variant="quiet" onClick={onNo}>
            Cancel
          </Button>
          <div className="flex-1" />
          <Button onClick={onSnooze}>Snooze 15 min</Button>
          <Button variant="main" onClick={onNow}>
            {words.now}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-5 overflow-y-auto p-6">
        <div className="flex flex-col gap-1">
          <span className="text-caption text-muted">{why}</span>
          {left === null ? (
            <>
              <h1 className="m-0 font-display text-subtitle">{words.doing} when you're done</h1>
              <p className="m-0 text-soft">
                You're using the PC, so it waits. After 2 minutes without the keyboard or mouse it counts down a minute.
              </p>
            </>
          ) : (
            <>
              <h1 className="m-0 font-display text-subtitle">
                {words.doing} in <span className="tabular-nums">{clock(left)}</span>
              </h1>
              <Drain endsAt={asking.endsAt!} seconds={60} />
            </>
          )}
        </div>
        <Plan asking={asking} ticks={ticks} onTicks={onTicks} />
        {error}
      </div>
    </SmallWindow>
  );
}

/** The last seconds before the PC goes off, after a yes. */
function LastChance({ what, endsAt, onCancel, error }: { what: string; endsAt: string; onCancel: () => void; error: ReactNode }) {
  const left = useSecondsLeft(endsAt) ?? 0;
  return (
    <SmallWindow
      label={what}
      footer={
        <>
          <div className="flex-1">
            <KeyHint keys="Esc">cancel</KeyHint>
          </div>
          <Button variant="main" autoFocus onClick={onCancel}>
            Cancel
          </Button>
        </>
      }
    >
      <div className="flex flex-1 flex-col justify-center gap-4 p-6">
        <div className="flex items-baseline gap-3">
          <span className="font-display text-[64px] leading-[72px] font-semibold text-ink tabular-nums">{left}</span>
          <span className="text-subtitle text-soft">{left === 1 ? 'second' : 'seconds'}</span>
        </div>
        <Drain endsAt={endsAt} seconds={10} />
        <div className="flex flex-col gap-1">
          <h1 className="m-0 text-body font-semibold">{what}</h1>
          <p className="m-0 text-soft">Cancel now to keep the PC on.</p>
        </div>
        {error}
      </div>
    </SmallWindow>
  );
}

/** A thin bar that empties as the time runs out. */
function Drain({ endsAt, seconds }: { endsAt: string; seconds: number }) {
  const [start] = useState(() => {
    const left = (new Date(endsAt).getTime() - Date.now()) / 1000;
    return Math.max(0, Math.min(1, left / seconds));
  });
  const [go, setGo] = useState(false);
  useEffect(() => {
    const frame = requestAnimationFrame(() => setGo(true));
    return () => cancelAnimationFrame(frame);
  }, []);
  const duration = Math.max(0, (new Date(endsAt).getTime() - Date.now()) / 1000);
  return (
    <div className="h-1 w-full overflow-hidden rounded-full bg-raised" aria-hidden>
      <div
        className="h-full origin-left rounded-full bg-action-text"
        style={{
          transform: `scaleX(${go ? 0 : start})`,
          transition: go ? `transform ${duration}s linear` : undefined,
        }}
      />
    </div>
  );
}
