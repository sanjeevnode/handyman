import { ChevronDown, ChevronRight } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';

import { RunStatusIcon } from '@/components/RunStatus';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { api, errorText, onRunsChanged } from '@/lib/api';
import { dayHeading, size, STARTED_BY } from '@/lib/format';
import type { ActivityRow, Outcome, RunRow } from '@/lib/types';
import { cn } from '@/lib/utils';

const PAGE = 50;
const FILTERS: { id: 'all' | Outcome; label: string }[] = [
  { id: 'all', label: 'All' },
  { id: 'done', label: 'Done' },
  { id: 'skipped', label: 'Skipped' },
  { id: 'failed', label: 'Failed' },
  { id: 'stopped', label: 'Stopped' },
];
const timeFormat = new Intl.DateTimeFormat('en-GB', { hour: '2-digit', minute: '2-digit' });
const monthFormat = new Intl.DateTimeFormat('en-GB', { month: 'long' });

/** Everything Handyman did, newest first, in plain words. */
export function Activity() {
  const [runs, setRuns] = useState<RunRow[] | null>(null);
  const [more, setMore] = useState(false);
  const [freed, setFreed] = useState<number | null>(null);
  const [filter, setFilter] = useState<'all' | Outcome>('all');
  const [open, setOpen] = useState<number | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  const load = useCallback(() => {
    api.runs(undefined, PAGE).then(
      (page) => {
        setRuns(page);
        setMore(page.length === PAGE);
      },
      (error) => setProblem(errorText(error)),
    );
    api.totals().then((totals) => setFreed(totals.freedThisMonth), () => undefined);
  }, []);

  useEffect(() => {
    load();
    return onRunsChanged(load);
  }, [load]);

  async function loadMore() {
    if (!runs?.length) return;
    const page = await api.runs(runs[runs.length - 1].id, PAGE);
    setRuns([...runs, ...page]);
    setMore(page.length === PAGE);
  }

  const shown = (runs ?? []).filter((run) => filter === 'all' || run.outcome === filter);
  const days = new Map<string, RunRow[]>();
  for (const run of shown) {
    const day = dayHeading(run.startedAt);
    days.set(day, [...(days.get(day) ?? []), run]);
  }

  return (
    <div className="flex max-w-[960px] flex-col gap-5">
      <header className="flex items-end gap-4">
        <div className="flex flex-1 flex-col gap-1">
          <h1 className="m-0 font-display text-title">Activity</h1>
          <span className="text-muted">What ran, what started it and what happened, newest first.</span>
        </div>
        {freed !== null && (
          <div className="flex flex-col items-end">
            <span className="text-number font-display">{freed > 0 ? size(freed) : 'None yet'}</span>
            <span className="text-caption text-muted">freed in {monthFormat.format(new Date())}</span>
          </div>
        )}
      </header>

      <nav role="tablist" aria-label="Filter runs" className="flex gap-5 border-b border-line">
        {FILTERS.map((f) => {
          const count = (runs ?? []).filter((run) => f.id === 'all' || run.outcome === f.id).length;
          if (f.id !== 'all' && count === 0) return null;
          return (
            <button
              key={f.id}
              role="tab"
              aria-selected={filter === f.id}
              onClick={() => setFilter(f.id)}
              className={cn(
                '-mb-px border-b-2 pb-2',
                filter === f.id ? 'border-ink font-semibold text-ink' : 'border-transparent text-muted hover:text-ink',
              )}
            >
              {f.label} <span className="text-caption text-muted">{count}</span>
            </button>
          );
        })}
      </nav>

      {problem && <p className="m-0 text-danger-text">{problem}</p>}
      {runs && runs.length === 0 && (
        <Card className="p-6 text-soft">Nothing has run yet. When a task runs, what it did shows here.</Card>
      )}

      {[...days].map(([day, list]) => (
        <section key={day} className="flex flex-col gap-2">
          <h2 className="m-0 text-caption font-semibold text-muted">{day}</h2>
          <Card className="overflow-hidden">
            {list.map((run) => (
              <RunLine key={run.id} run={run} open={open === run.id} onToggle={() => setOpen(open === run.id ? null : run.id)} />
            ))}
          </Card>
        </section>
      ))}

      {more && (
        <Button className="self-start" onClick={() => void loadMore()}>
          Show older
        </Button>
      )}

      <p className="m-0 max-w-[640px] text-caption text-muted">
        Things sent to the Recycle Bin come back from the Recycle Bin. Permanent deletes, like build folders and temp files,
        can't be undone, which is why a task shows a preview the first time.
      </p>
    </div>
  );
}

function RunLine({ run, open, onToggle }: { run: RunRow; open: boolean; onToggle: () => void }) {
  const [lines, setLines] = useState<ActivityRow[] | null>(null);

  useEffect(() => {
    if (open && lines === null) api.activity(run.id).then(setLines, () => setLines([]));
  }, [open, lines, run.id]);

  const Chevron = open ? ChevronDown : ChevronRight;
  return (
    <div className="border-b border-line last:border-b-0">
      <button aria-expanded={open} onClick={onToggle} className="flex w-full items-start gap-3 px-4 py-3 text-left hover:bg-[rgb(245_245_247/0.03)]">
        <span className="w-11 shrink-0 pt-px text-caption text-muted tabular-nums">{timeFormat.format(new Date(run.startedAt))}</span>
        <RunStatusIcon run={run} className="mt-0.5" />
        <span className="flex min-w-0 flex-1 flex-col gap-0.5">
          <span>
            <span className="font-semibold">{run.taskName ?? 'A deleted task'}</span>
          </span>
          <span className="text-caption text-soft">{run.outcome === null ? 'Running…' : run.summary}</span>
          <span className="text-caption text-muted">{STARTED_BY[run.startedBy] ?? run.startedBy}</span>
        </span>
        {run.freedBytes > 0 ? (
          <span className="shrink-0 text-soft tabular-nums">{size(run.freedBytes)}</span>
        ) : run.changedBytes > 0 ? (
          <span className="shrink-0 text-muted tabular-nums" title="Sent to the Recycle Bin. Space is freed when it is emptied.">
            {size(run.changedBytes)} to Recycle Bin
          </span>
        ) : null}
        <Chevron className="mt-0.5 size-4 shrink-0 text-muted" />
      </button>
      {open && (
        <div className="flex flex-col gap-1 px-4 pb-3 pl-[88px]">
          {lines === null && <span className="text-caption text-muted">Loading…</span>}
          {lines?.length === 0 && <span className="text-caption text-muted">No changes were made.</span>}
          {lines?.slice(0, 200).map((line) => (
            <span key={line.id} className="flex gap-2 text-caption">
              <span className={cn('w-16 shrink-0', KIND_COLOUR[line.kind] ?? 'text-soft')}>{KIND_WORD[line.kind] ?? line.kind}</span>
              <span data-selectable className="min-w-0 flex-1 truncate font-mono text-soft" title={line.path ?? undefined}>
                {line.path ?? ''}
                {line.detail && <span className="font-sans text-muted"> · {line.detail}</span>}
              </span>
              {line.bytes ? <span className="shrink-0 text-muted tabular-nums">{size(line.bytes)}</span> : null}
            </span>
          ))}
          {lines && lines.length > 200 && <span className="text-caption text-muted">…and {lines.length - 200} more</span>}
        </div>
      )}
    </div>
  );
}

const KIND_WORD: Record<string, string> = {
  deleted: 'Deleted',
  recycled: 'To Bin',
  moved: 'Moved',
  closed: 'Closed',
  ran: 'Ran',
  power: 'Done',
  skipped: 'Skipped',
  failed: 'Failed',
};
const KIND_COLOUR: Record<string, string> = { skipped: 'text-warn', failed: 'text-danger-text' };
