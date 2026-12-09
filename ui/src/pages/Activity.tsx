import { ChevronDown, ChevronRight, Undo2 } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';

import { Empty, Group, Page, PageHeader } from '@/components/Layout';
import { RunStatusIcon } from '@/components/RunStatus';
import { Button } from '@/components/ui/button';
import { api, errorText, onRunsChanged } from '@/lib/api';
import { dayHeading, moveTarget, size, STARTED_BY } from '@/lib/format';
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
    <Page>
      <PageHeader
        title="Activity"
        description="What ran, what started it and what changed, newest first."
        actions={
          freed !== null && (
            <div className="flex flex-col items-end">
              <span className="font-display text-subtitle">{freed > 0 ? size(freed) : 'Nothing yet'}</span>
              <span className="text-caption text-muted">freed in {monthFormat.format(new Date())}</span>
            </div>
          )
        }
      />

      <nav role="tablist" aria-label="Show runs" className="-mt-4 flex gap-1">
        {FILTERS.map((f) => {
          const count = (runs ?? []).filter((run) => f.id === 'all' || run.outcome === f.id).length;
          if (f.id !== 'all' && count === 0) return null;
          const on = filter === f.id;
          return (
            <button
              key={f.id}
              type="button"
              role="tab"
              aria-selected={on}
              onClick={() => setFilter(f.id)}
              className={cn(
                'relative flex h-8 items-center gap-1.5 rounded-[var(--radius-control)] px-3 transition-colors',
                on ? 'text-ink' : 'text-soft hover:bg-hover hover:text-ink',
              )}
            >
              {f.label}
              <span className="text-caption text-muted tabular-nums">{count}</span>
              {on && <span className="absolute inset-x-3 bottom-0 h-[3px] rounded-full bg-brand-light" aria-hidden />}
            </button>
          );
        })}
      </nav>

      {problem && <p className="m-0 text-danger-text">{problem}</p>}
      {runs && runs.length === 0 && <Empty title="Nothing has run yet">When a task runs, what it did shows here.</Empty>}

      {[...days].map(([day, list]) => (
        <Group key={day} title={day}>
          {list.map((run) => (
            <RunLine key={run.id} run={run} open={open === run.id} onToggle={() => setOpen(open === run.id ? null : run.id)} />
          ))}
        </Group>
      ))}

      {more && (
        <Button className="self-start" onClick={() => void loadMore()}>
          Show older
        </Button>
      )}

      <p className="m-0 max-w-[640px] text-caption text-muted">
        Moved files and things sent to the Recycle Bin can be undone here for 30 days. Temp files and other things deleted
        for good can't be brought back.
      </p>
    </Page>
  );
}

/** Whether a line can be undone now. */
function undoable(line: ActivityRow): boolean {
  return !!line.undo && line.undo.undoneAt === null && new Date(line.undo.expiresAt).getTime() > Date.now();
}

function RunLine({ run, open, onToggle }: { run: RunRow; open: boolean; onToggle: () => void }) {
  const [lines, setLines] = useState<ActivityRow[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [said, setSaid] = useState<string | null>(null);

  useEffect(() => {
    if (open && lines === null) api.activity(run.id).then(setLines, () => setLines([]));
  }, [open, lines, run.id]);

  async function undo(ids: number[]) {
    setBusy(true);
    try {
      const answer = await api.undo(ids);
      setSaid(answer.sentence);
    } catch (error) {
      setSaid(errorText(error));
    } finally {
      setBusy(false);
      api.activity(run.id).then(setLines, () => undefined);
    }
  }

  const canUndo = (lines ?? []).filter(undoable);
  const Chevron = open ? ChevronDown : ChevronRight;
  return (
    <div className="border-b border-line last:border-b-0">
      <button
        type="button"
        aria-expanded={open}
        onClick={onToggle}
        className="flex min-h-16 w-full items-start gap-4 px-4 py-3 text-left transition-colors duration-150 hover:bg-hover"
      >
        <span className="w-11 shrink-0 pt-px text-caption text-muted tabular-nums">{timeFormat.format(new Date(run.startedAt))}</span>
        <RunStatusIcon run={run} className="mt-0.5" />
        <span className="flex min-w-0 flex-1 flex-col gap-0.5">
          <span>
            <span className="text-ink">{run.taskName ?? 'A deleted task'}</span>
          </span>
          <span className="text-caption text-muted">
            {run.outcome === null ? 'Running…' : run.summary} · {STARTED_BY[run.startedBy] ?? run.startedBy}
          </span>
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
        <div className="flex flex-col gap-1 px-4 pb-4 pl-[100px]">
          {(canUndo.length > 1 || said) && (
            <div className="mb-2 flex min-h-8 items-center gap-3">
              {canUndo.length > 1 && (
                <Button size="sm" disabled={busy} onClick={() => void undo(canUndo.map((line) => line.id))}>
                  <Undo2 className="size-4" />
                  Undo all {canUndo.length}
                </Button>
              )}
              {said && (
                <span role="status" className="text-caption text-soft">
                  {said}
                </span>
              )}
            </div>
          )}
          {lines === null && <span className="text-caption text-muted">Loading…</span>}
          {lines?.length === 0 && <span className="text-caption text-muted">No changes were made.</span>}
          {lines?.slice(0, 200).map((line) =>
            line.kind === 'output' ? (
              <pre
                key={line.id}
                data-selectable
                aria-label="What it printed"
                className="m-0 mb-1 ml-[72px] max-h-64 overflow-auto rounded-[var(--radius-control)] border border-line bg-page px-3 py-2 font-mono text-code whitespace-pre-wrap break-all text-soft"
              >
                {line.detail}
              </pre>
            ) : (
            <span key={line.id} className="flex min-h-6 items-center gap-2 text-caption">
              <span className={cn('w-16 shrink-0', KIND_COLOUR[line.kind] ?? 'text-soft')}>{KIND_WORD[line.kind] ?? line.kind}</span>
              <span data-selectable className="min-w-0 flex-1 truncate font-mono text-soft" title={line.path ?? undefined}>
                {line.path ?? ''}
                {line.detail && (
                  <span className={line.path ? 'font-sans text-muted' : line.kind === 'ran' ? undefined : 'font-sans'}>
                    {line.kind === 'moved' ? ` → ${moveTarget(line.path, line.detail)}` : line.path ? ` · ${line.detail}` : line.detail}
                  </span>
                )}
              </span>
              {line.bytes ? <span className="shrink-0 text-muted tabular-nums">{size(line.bytes)}</span> : null}
              {line.undo?.undoneAt ? (
                <span className="w-14 shrink-0 text-right text-muted">Undone</span>
              ) : undoable(line) ? (
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void undo([line.id])}
                  className="w-14 shrink-0 rounded-[var(--radius-control)] text-right text-action-text hover:underline disabled:opacity-50"
                >
                  Undo
                </button>
              ) : null}
            </span>
            ),
          )}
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
