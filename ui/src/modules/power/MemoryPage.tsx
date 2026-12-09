import { LoaderCircle, RefreshCw } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';

import { Page, PageHeader } from '@/components/Layout';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { api, errorText } from '@/lib/api';
import { size } from '@/lib/format';
import type { MemoryView } from '@/lib/types';
import { sentence } from '@/lib/useRun';
import { cn } from '@/lib/utils';

/**
 * Free up memory: what uses memory now, biggest first, and Close for the apps picked. No
 * RAM cleaner: Windows already gives cached memory back when an app needs it.
 */
export function MemoryPage() {
  const [view, setView] = useState<MemoryView | null>(null);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [closing, setClosing] = useState(false);
  const [notice, setNotice] = useState<{ text: string; error?: boolean } | null>(null);

  const load = useCallback(() => {
    api.memory.overview().then(
      (next) => {
        setView(next);
        // Apps that are gone are no longer picked.
        setPicked((current) => new Set([...current].filter((exe) => next.apps.some((app) => app.exe === exe))));
      },
      (error) => setNotice({ text: errorText(error), error: true }),
    );
  }, []);

  useEffect(load, [load]);

  const toggle = (exe: string, on: boolean) =>
    setPicked((current) => {
      const next = new Set(current);
      if (on) next.add(exe);
      else next.delete(exe);
      return next;
    });

  const close = async () => {
    setNotice(null);
    setClosing(true);
    try {
      const result = await api.memory.close([...picked]);
      if (result.result === 'recorded') {
        setNotice({ text: sentence(result.run.summary ?? 'Done'), error: result.run.outcome === 'failed' });
      }
      setPicked(new Set());
    } catch (error) {
      setNotice({ text: errorText(error), error: true });
    } finally {
      setClosing(false);
      load();
    }
  };

  const apps = view?.apps ?? [];
  const biggest = Math.max(1, ...apps.map((app) => app.bytes));
  const back = apps.filter((app) => picked.has(app.exe)).reduce((sum, app) => sum + app.bytes, 0);

  return (
    <Page>
      <PageHeader
        title="Memory"
        description="What uses memory now. Closing an app gives its memory back. There's nothing else to clean: Windows already reuses cached memory."
        actions={
          <Button variant="quiet" onClick={load}>
            <RefreshCw /> Refresh
          </Button>
        }
      />

      {view && <MemoryBar view={view} back={back} />}

      <section className="flex flex-col gap-2">
        <div className="flex items-end gap-4">
          <div className="flex min-w-0 flex-1 flex-col">
            <h2 className="m-0 text-body font-semibold">Biggest apps</h2>
            <p className="m-0 text-caption text-muted">
              All of an app's processes together. Windows' own programs and Handyman aren't listed.
            </p>
          </div>
          {notice && (
            <span className={cn('text-caption', notice.error ? 'text-danger-text' : 'text-action-text')} aria-live="polite">
              {notice.text}
            </span>
          )}
          <Button variant="main" disabled={picked.size === 0 || closing} onClick={() => void close()}>
            {closing && <LoaderCircle className="animate-spin" />}
            {closing ? 'Closing' : picked.size > 1 ? `Close ${picked.size} apps` : 'Close app'}
          </Button>
        </div>
        <Card className="overflow-hidden">
          {view === null && <p className="m-0 px-4 py-6 text-muted">Looking at what's running…</p>}
          {view !== null && apps.length === 0 && <p className="m-0 px-4 py-6 text-soft">No apps of yours are using much memory.</p>}
          {apps.map((app) => {
            const on = picked.has(app.exe);
            return (
              <div key={app.exe} className="flex min-h-16 items-center gap-4 border-b border-line px-4 py-3 last:border-b-0">
                <Checkbox
                  checked={on}
                  disabled={app.kept}
                  onCheckedChange={(checked) => toggle(app.exe, checked)}
                  label={`Close ${app.name}`}
                />
                <div className="flex min-w-0 flex-1 flex-col gap-2">
                  <div className="flex items-baseline gap-3">
                    <span className="min-w-0 flex-1 truncate text-ink">{app.name}</span>
                    <span className="shrink-0 text-ink tabular-nums">{size(app.bytes)}</span>
                  </div>
                  <div className="flex items-center gap-3">
                    <div className="h-1 flex-1 overflow-hidden rounded-full bg-raised" aria-hidden>
                      <span
                        className={cn('block h-full rounded-full transition-colors', on ? 'bg-chart-now' : 'bg-chart')}
                        style={{ width: `${Math.max(1, (app.bytes / biggest) * 100)}%` }}
                      />
                    </div>
                    <span className="w-[220px] shrink-0 text-right text-caption text-muted">
                      {app.kept
                        ? 'On your never-close list'
                        : `${app.open ? 'Open' : 'In the background'} · ${app.processes} ${app.processes === 1 ? 'process' : 'processes'}`}
                    </span>
                  </div>
                </div>
              </div>
            );
          })}
        </Card>
        <p className="m-0 text-caption text-muted">
          An app that asks to save gets the choice to wait. Change the never-close list in Settings.
        </p>
      </section>
    </Page>
  );
}

/** Memory in use as one bar: the part the picked apps would give back in Teal, the rest in grey. */
function MemoryBar({ view, back }: { view: MemoryView; back: number }) {
  const free = Math.max(0, view.total - view.used);
  const share = (bytes: number) => (view.total > 0 ? (bytes / view.total) * 100 : 0);
  const kept = Math.max(0, view.used - back);
  return (
    <Card className="flex flex-col gap-4 p-6">
      <div className="flex flex-wrap items-baseline gap-x-6 gap-y-1">
        <span className="flex items-baseline gap-2">
          <span className="font-display text-number tabular-nums">{size(free)}</span>
          <span className="text-soft">free of {size(view.total)}</span>
        </span>
        {back > 0 && (
          <span className="flex items-baseline gap-2 text-action-text">
            <span className="tabular-nums">+{size(back)}</span>
            <span>after closing what you picked</span>
          </span>
        )}
      </div>
      <div
        role="meter"
        aria-label="Memory in use"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(share(view.used))}
        className="flex h-2 gap-0.5 overflow-hidden rounded-full bg-raised"
      >
        <span className="h-full rounded-full bg-chart" style={{ width: `${share(kept)}%` }} />
        {back > 0 && <span className="h-full rounded-full bg-chart-now" style={{ width: `${share(back)}%` }} />}
      </div>
      <div className="flex justify-between text-caption text-muted tabular-nums">
        <span>{size(view.used)} used</span>
        <span>{Math.round(share(view.used))}% in use</span>
      </div>
    </Card>
  );
}
