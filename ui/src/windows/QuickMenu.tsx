import { getCurrentWindow } from '@tauri-apps/api/window';
import { Search } from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import { Keys } from '@/components/Keys';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { api, errorText, onEvent } from '@/lib/api';
import { clockTime } from '@/lib/format';
import { inApp } from '@/lib/tauri';
import type { QuickItem } from '@/lib/types';
import { cn } from '@/lib/utils';
import { KeyHint, SmallWindow } from '@/windows/SmallWindow';

export type QuickMode = 'menu' | 'timer';

/** Hides the small window; it stays loaded, so the next shortcut opens it at once. */
function hide() {
  if (inApp) void getCurrentWindow().hide();
}

/**
 * The quick menu: everything Handyman can do now, one shortcut away. Type to find, arrow
 * keys to move, Enter to run. The same window shows the shutdown timer.
 */
export function Quick({ initial }: { initial: QuickMode }) {
  const [mode, setMode] = useState<QuickMode>(initial);
  // Each time the window is shown again it starts fresh.
  const [opened, setOpened] = useState(0);

  useEffect(
    () =>
      onEvent<QuickMode | null>('quick-mode', (next) => {
        setMode(next === 'timer' ? 'timer' : 'menu');
        setOpened((count) => count + 1);
      }),
    [],
  );

  // Clicking anywhere else closes it, as a menu does.
  useEffect(() => {
    if (!inApp) return;
    const stop = getCurrentWindow().onFocusChanged(({ payload: focused }) => {
      if (!focused) hide();
    });
    return () => void stop.then((unlisten) => unlisten());
  }, []);

  return mode === 'timer' ? (
    <TimerBox key={opened} onBack={() => setMode('menu')} />
  ) : (
    <Menu key={opened} onTimer={() => setMode('timer')} />
  );
}

function Menu({ onTimer }: { onTimer: () => void }) {
  const [items, setItems] = useState<QuickItem[] | null>(null);
  const [query, setQuery] = useState('');
  const [selected, setSelected] = useState(0);
  const [problem, setProblem] = useState<string | null>(null);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    api.quick.items().then(setItems, (error) => setProblem(errorText(error)));
  }, []);

  const shown = useMemo(() => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    return (items ?? []).filter((item) => {
      const text = `${item.label} ${item.detail ?? ''} ${item.group}`.toLowerCase();
      return words.every((word) => text.includes(word));
    });
  }, [items, query]);

  useEffect(() => setSelected(0), [query]);

  // Keeps the selected line in view.
  useEffect(() => {
    listRef.current?.querySelector(`[data-index="${selected}"]`)?.scrollIntoView({ block: 'nearest' });
  }, [selected]);

  const run = useCallback(
    (item: QuickItem | undefined) => {
      if (!item) return;
      if (item.id === 'timer') {
        onTimer();
        return;
      }
      setProblem(null);
      api.quick.run(item.id).then(hide, (error) => setProblem(errorText(error)));
    },
    [onTimer],
  );

  const onKeyDown = (event: React.KeyboardEvent) => {
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      setSelected((index) => Math.min(index + 1, shown.length - 1));
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      setSelected((index) => Math.max(index - 1, 0));
    } else if (event.key === 'Enter') {
      event.preventDefault();
      run(shown[selected]);
    } else if (event.key === 'Escape') {
      event.preventDefault();
      if (query) setQuery('');
      else hide();
    }
  };

  // Lines with a heading above each group, keeping one index across all of them.
  let index = -1;
  const groups = [...new Set(shown.map((item) => item.group))];

  return (
    <SmallWindow
      label="Quick menu"
      footer={
        <div className="flex flex-1 items-center gap-4">
          <KeyHint keys="↑↓">move</KeyHint>
          <KeyHint keys="Enter">run</KeyHint>
          <KeyHint keys="Esc">close</KeyHint>
          {problem && <span className="ml-auto truncate text-caption text-danger-text">{problem}</span>}
        </div>
      }
    >
      <div className="flex h-12 shrink-0 items-center gap-3 border-b border-line px-4" onKeyDown={onKeyDown}>
        <Search className="size-4 shrink-0 text-muted" strokeWidth={1.5} aria-hidden />
        <input
          autoFocus
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder="Search"
          aria-label="Search"
          aria-controls="quick-list"
          aria-activedescendant={shown[selected] ? `quick-${selected}` : undefined}
          className="h-full min-w-0 flex-1 bg-transparent text-body text-ink placeholder:text-muted focus:outline-none"
        />
      </div>
      <div ref={listRef} id="quick-list" role="listbox" aria-label="What Handyman can do" className="min-h-0 flex-1 overflow-y-auto py-2">
        {items !== null && shown.length === 0 && <p className="m-0 px-4 py-3 text-soft">Nothing matches "{query}"</p>}
        {groups.map((group) => (
          <div key={group} role="group" aria-label={group} className="flex flex-col pb-2">
            <span className="px-4 pt-2 pb-1 text-caption text-muted">{group}</span>
            {shown
              .filter((item) => item.group === group)
              .map((item) => {
                index += 1;
                const mine = index;
                const on = mine === selected;
                return (
                  <div
                    key={item.id}
                    id={`quick-${mine}`}
                    data-index={mine}
                    role="option"
                    aria-selected={on}
                    onMouseMove={() => setSelected(mine)}
                    onClick={() => run(item)}
                    className={cn(
                      'relative mx-2 flex h-9 cursor-default items-center gap-3 rounded-[var(--radius-control)] px-3',
                      on && 'bg-selected',
                    )}
                  >
                    {on && <span className="absolute top-2.5 left-0 h-4 w-[3px] rounded-full bg-action-text" aria-hidden />}
                    <span className="min-w-0 flex-1 truncate text-ink">{item.label}</span>
                    {item.detail === 'off' && <span className="text-caption text-muted">Off</span>}
                    {item.keys && <Keys keys={item.keys} />}
                  </div>
                );
              })}
          </div>
        ))}
      </div>
    </SmallWindow>
  );
}

const PRESETS: [number, string][] = [
  [15, '15 min'],
  [30, '30 min'],
  [60, '1 hour'],
  [120, '2 hours'],
];

/** The shutdown timer: in so many minutes, or at a time of day. */
function TimerBox({ onBack }: { onBack: () => void }) {
  const [at, setAt] = useState<string | null | undefined>(undefined);
  const [time, setTime] = useState('');
  const [problem, setProblem] = useState<string | null>(null);

  const load = useCallback(() => {
    api.timer.get().then((timer) => setAt(timer?.at ?? null), (error) => setProblem(errorText(error)));
  }, []);

  useEffect(() => {
    load();
    return onEvent('timer-changed', load);
  }, [load]);

  const set = (when: { minutes: number } | { at: string }) => {
    setProblem(null);
    api.timer.set(when).then(hide, (error) => setProblem(errorText(error)));
  };

  const onKeyDown = (event: React.KeyboardEvent) => {
    if (event.key === 'Escape') {
      event.preventDefault();
      hide();
    }
  };

  return (
    <SmallWindow
      label="Shutdown timer"
      footer={
        <>
          <div className="flex flex-1 items-center gap-4">
            <KeyHint keys="Esc">close</KeyHint>
          </div>
          <Button variant="quiet" onClick={onBack}>
            Quick menu
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-6 overflow-y-auto p-6" onKeyDown={onKeyDown}>
        <div className="flex flex-col gap-1">
          <h1 className="m-0 font-display text-subtitle">Shut down later</h1>
          <p className="m-0 text-soft">
            {at
              ? `The PC shuts down at ${clockTime(at)}. Setting a new time replaces it.`
              : 'A minute before, a box lets you snooze or cancel it.'}
          </p>
        </div>

        {at && (
          <div className="flex items-center gap-3 rounded-[var(--radius-card)] border border-line bg-card px-4 py-3">
            <span className="flex-1 text-ink">
              Shuts down at <span className="tabular-nums">{clockTime(at)}</span>
            </span>
            <Button
              size="sm"
              onClick={() => api.timer.cancel().then(load, (error) => setProblem(errorText(error)))}
            >
              Cancel the timer
            </Button>
          </div>
        )}

        <div className="flex flex-col gap-2">
          <span className="text-caption text-muted">In</span>
          <div className="grid grid-cols-4 gap-2">
            {PRESETS.map(([minutes, label], index) => (
              <Button key={minutes} autoFocus={index === 0 && !at} onClick={() => set({ minutes })}>
                {label}
              </Button>
            ))}
          </div>
        </div>

        <form
          className="flex flex-col gap-2"
          onSubmit={(event) => {
            event.preventDefault();
            if (time) set({ at: time });
          }}
        >
          <label htmlFor="timer-at" className="text-caption text-muted">
            At
          </label>
          <div className="flex gap-2">
            <Input id="timer-at" type="time" value={time} onChange={(event) => setTime(event.target.value)} className="w-32" />
            <Button type="submit" variant="main" disabled={!time}>
              Set
            </Button>
          </div>
        </form>

        {problem && <p className="m-0 text-caption text-danger-text">{problem}</p>}
      </div>
    </SmallWindow>
  );
}
