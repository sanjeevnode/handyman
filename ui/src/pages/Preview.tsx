import { CircleCheck, TriangleAlert } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';

import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { api, errorText } from '@/lib/api';
import { age, size } from '@/lib/format';
import { useNav } from '@/lib/nav';
import type { Change, PlanItem, RunRow, TaskPlan } from '@/lib/types';

/** How many items show before "Show all". */
const FIRST = 8;

const VERB: Record<Change, [string, string]> = {
  deleteForever: ['Delete', 'permanently'],
  toRecycleBin: ['Send', 'to the Recycle Bin'],
  move: ['Move', ''],
  closeApp: ['Close', ''],
  runCommand: ['Run', ''],
  power: ['Do', ''],
};

/**
 * What a task found, before it changes anything. Untick an item to keep it. Approving acts
 * on exactly what is listed here, less what was unticked.
 */
export function Preview({ taskId }: { taskId: number }) {
  const { go } = useNav();
  const [plan, setPlan] = useState<TaskPlan | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [kept, setKept] = useState<Set<string>>(new Set());
  const [showAll, setShowAll] = useState(false);
  const [working, setWorking] = useState(false);
  const [done, setDone] = useState<RunRow | null>(null);

  useEffect(() => {
    api
      .waitingPreview(taskId)
      .then((waiting) => waiting ?? api.preview(taskId))
      .then(setPlan, (error) => setProblem(errorText(error)));
  }, [taskId]);

  const items = useMemo(
    () => (plan?.steps.flatMap((step) => step.items) ?? []).slice().sort((a, b) => b.bytes - a.bytes),
    [plan],
  );
  const skipped = plan?.steps.flatMap((step) => step.skipped) ?? [];
  const included = items.filter((item) => !item.path || !kept.has(item.path));
  const total = included.reduce((sum, item) => sum + item.bytes, 0);
  const change = items[0]?.change ?? 'deleteForever';

  const groups = useMemo(() => {
    const totals = new Map<string, number>();
    for (const item of included) totals.set(item.group, (totals.get(item.group) ?? 0) + item.bytes);
    return [...totals].sort((a, b) => b[1] - a[1]);
  }, [included]);
  const biggest = groups[0]?.[1] ?? 1;

  async function approve() {
    setWorking(true);
    setProblem(null);
    try {
      const result = await api.run(taskId, { approve: { keep: [...kept] } });
      if (result.result === 'recorded') setDone(result.run);
      else setProblem('It still needs your answer. Open the task again.');
    } catch (error) {
      setProblem(errorText(error));
    } finally {
      setWorking(false);
    }
  }

  const crumbs = (
    <button className="self-start text-caption text-muted hover:text-ink" onClick={() => go({ page: 'tasks' })}>
      Tasks / {plan?.taskName ?? '…'} / Preview
    </button>
  );

  if (done) {
    return (
      <div className="flex max-w-[860px] flex-col gap-5">
        {crumbs}
        <Card className="flex flex-col items-start gap-2 p-6">
          <CircleCheck className="size-7 text-action-text" />
          <h1 className="m-0 font-display text-title">{done.outcome === 'done' ? 'Done' : 'Finished'}</h1>
          <p className="m-0 text-soft">
            {done.summary}
            {done.freedBytes > 0 && `. Freed ${size(done.freedBytes)}.`}
          </p>
          <span className="text-caption text-muted">Next time it runs on its own, without asking. If you change its steps, you see a preview again.</span>
          <div className="mt-2 flex gap-2">
            <Button variant="main" onClick={() => go({ page: 'activity' })}>
              See what it did
            </Button>
            <Button onClick={() => go({ page: 'tasks' })}>Back to Tasks</Button>
          </div>
        </Card>
      </div>
    );
  }

  if (!plan) {
    return (
      <div className="flex flex-col gap-3">
        {crumbs}
        <p className={problem ? 'text-danger-text' : 'text-muted'}>{problem ?? 'Looking… nothing is changed while it looks.'}</p>
      </div>
    );
  }

  const [verb, how] = VERB[change];
  const shown = showAll ? items : items.slice(0, FIRST);
  const hidden = items.slice(FIRST);

  return (
    <div className="flex max-w-[860px] flex-col gap-5">
      <header className="flex flex-col gap-1">
        {crumbs}
        <h1 className="m-0 font-display text-title">
          {items.length === 0 ? 'Nothing to do' : `Would free ${size(total)} from ${included.length} ${included.length === 1 ? 'item' : 'items'}`}
        </h1>
        <span className="text-muted">Found just now. Nothing has been changed yet.</span>
      </header>

      {groups.length > 1 && (
        <Card className="flex flex-col gap-2.5 p-4">
          <h2 className="m-0 text-body font-semibold">By kind</h2>
          {groups.map(([group, bytes]) => (
            <div key={group} className="grid grid-cols-[140px_1fr_80px] items-center gap-3">
              <span className="truncate font-mono text-code text-soft">{group}</span>
              <span className="h-2 bg-line" aria-hidden>
                <span className="block h-full bg-brand" style={{ width: `${Math.max(2, (bytes / biggest) * 100)}%` }} />
              </span>
              <span className="text-right text-caption text-soft tabular-nums">{size(bytes)}</span>
            </div>
          ))}
        </Card>
      )}

      {items.length > 0 && (
        <Card className="overflow-hidden">
          <div className="flex items-baseline justify-between border-b border-line px-4 py-3">
            <h2 className="m-0 text-body font-semibold">{plan.steps.map((s) => s.name).join(', ')}</h2>
            <span className="text-caption text-muted">Biggest first · untick to keep</span>
          </div>
          {shown.map((item, index) => (
            <ItemRow
              key={item.path ?? index}
              item={item}
              kept={!!item.path && kept.has(item.path)}
              onKeep={(keep) => {
                if (!item.path) return;
                const next = new Set(kept);
                if (keep) next.add(item.path);
                else next.delete(item.path);
                setKept(next);
              }}
            />
          ))}
          {!showAll && hidden.length > 0 && (
            <div className="flex items-center justify-between px-4 py-2.5">
              <span className="text-caption text-muted">
                {hidden.length} smaller {hidden.length === 1 ? 'item' : 'items'}, {size(hidden.reduce((s, i) => s + i.bytes, 0))}
              </span>
              <Button size="sm" variant="quiet" onClick={() => setShowAll(true)}>
                Show all
              </Button>
            </div>
          )}
        </Card>
      )}

      {skipped.length > 0 && (
        <Card className="flex flex-col gap-1.5 p-4">
          <h2 className="m-0 flex items-center gap-1.5 text-body font-semibold">
            <TriangleAlert className="size-4 text-warn" /> Left alone: {skipped.length}
          </h2>
          {skipped.map((item, index) => (
            <span key={index} className="text-caption text-soft">
              <span className="font-mono text-code">{item.path ?? 'An item'}</span> · {item.why}
            </span>
          ))}
        </Card>
      )}

      {problem && <p className="m-0 text-danger-text">{problem}</p>}

      <footer className="flex items-center gap-2">
        {items.length > 0 ? (
          <Button variant={change === 'deleteForever' ? 'danger' : 'main'} disabled={working || included.length === 0} onClick={() => void approve()}>
            {working ? 'Working…' : `${verb} ${included.length} ${included.length === 1 ? 'item' : 'items'} ${how}`.trim()}
          </Button>
        ) : null}
        <Button onClick={() => go({ page: 'tasks' })}>Close</Button>
      </footer>
    </div>
  );
}

function ItemRow({ item, kept, onKeep }: { item: PlanItem; kept: boolean; onKeep: (keep: boolean) => void }) {
  const [folder, name] = splitPath(item.path ?? item.detail ?? '');
  return (
    <div className="flex items-center gap-3 border-b border-line px-4 py-2.5 last:border-b-0">
      <Checkbox checked={!kept} onCheckedChange={(on) => onKeep(!on)} label={`Include ${item.path ?? ''}`} />
      <div className={kept ? 'flex min-w-0 flex-1 flex-col opacity-50' : 'flex min-w-0 flex-1 flex-col'}>
        <span data-selectable className="truncate font-mono text-code">
          <span className="text-muted">{folder}</span>
          {name}
        </span>
        {item.modified && <span className="text-caption text-muted">Last changed {age(item.modified)} ago</span>}
        {item.change === 'move' && item.to && <span className="text-caption text-muted">To {item.to}</span>}
      </div>
      <span className="text-soft tabular-nums">{item.bytes > 0 ? size(item.bytes) : ''}</span>
    </div>
  );
}

/** "D:\Projects\shop-app\" and "node_modules", so the last part can stand out. */
function splitPath(path: string): [string, string] {
  const cut = Math.max(path.lastIndexOf('\\'), path.lastIndexOf('/'));
  return cut < 0 ? ['', path] : [path.slice(0, cut + 1), path.slice(cut + 1)];
}
