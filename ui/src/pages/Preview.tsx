import { CircleCheck, ShieldCheck, TriangleAlert } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';

import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { api, errorText } from '@/lib/api';
import { age, size } from '@/lib/format';
import { useNav } from '@/lib/nav';
import type { PlanItem, RunRow, TaskPlan } from '@/lib/types';

/** How many items show before "Show all". */
const FIRST = 8;

/** A plan item with the kind of step it came from. */
type Row = PlanItem & { stepType: string };

/**
 * One item in the preview. The time tells apart two items at the same path, such as a file
 * that is in the Recycle Bin twice.
 */
function rowKey(item: PlanItem) {
  return `${item.path ?? ''}\n${item.modified ?? ''}`;
}

/** How many skipped items show before "Show all". */
const FIRST_SKIPPED = 6;

/**
 * What a task found, before it changes anything. Untick an item to keep it. Approving acts
 * on exactly what is listed here, less what was unticked.
 */
export function Preview({ taskId }: { taskId: number }) {
  const { go } = useNav();
  const [plan, setPlan] = useState<TaskPlan | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [kept, setKept] = useState<Set<string>>(new Set());
  const [protectedPaths, setProtectedPaths] = useState<Set<string>>(new Set());
  const [showAll, setShowAll] = useState(false);
  const [showAllSkipped, setShowAllSkipped] = useState(false);
  const [working, setWorking] = useState(false);
  const [done, setDone] = useState<RunRow | null>(null);

  useEffect(() => {
    api
      .waitingPreview(taskId)
      .then((waiting) => waiting ?? api.preview(taskId))
      .then(setPlan, (error) => setProblem(errorText(error)));
  }, [taskId]);

  const items: Row[] = useMemo(
    () =>
      (plan?.steps.flatMap((step) => step.items.map((item) => ({ ...item, stepType: step.step.type }))) ?? [])
        .slice()
        .sort((a, b) => b.bytes - a.bytes),
    [plan],
  );
  const skipped = plan?.steps.flatMap((step) => step.skipped) ?? [];
  const warnings = [plan?.warning, ...(plan?.steps.map((step) => step.warning) ?? [])].filter(Boolean) as string[];
  const included = items.filter((item) => !item.path || !kept.has(rowKey(item)));
  const forever = included.filter((item) => item.change === 'deleteForever');
  const recycled = included.filter((item) => item.change === 'toRecycleBin');
  const sum = (list: Row[]) => list.reduce((total, item) => total + item.bytes, 0);

  function keep(keys: string[], yes: boolean) {
    setKept((current) => {
      const next = new Set(current);
      for (const key of keys) {
        if (yes) next.add(key);
        else next.delete(key);
      }
      return next;
    });
  }

  async function neverTouch(path: string) {
    setProblem(null);
    try {
      await api.neverTouch.add(path);
      setProtectedPaths((current) => new Set(current).add(path));
      keep(
        items.filter((item) => item.path === path).map(rowKey),
        true,
      );
    } catch (error) {
      setProblem(errorText(error));
    }
  }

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
      const unticked = items
        .filter((item) => item.path && kept.has(rowKey(item)))
        .map((item) => ({ path: item.path!, modified: item.modified ?? null }));
      const result = await api.run(taskId, { approve: { keep: unticked } });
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
          <span className="text-caption text-muted">
            Next time it runs on its own, without asking. You see a preview again if you change its steps, or if a run
            would remove much more than usual.
          </span>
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

  const shown = showAll ? items : items.slice(0, FIRST);
  const hidden = items.slice(FIRST);
  const count = (n: number) => `${n} ${n === 1 ? 'item' : 'items'}`;
  const title =
    items.length === 0
      ? 'Nothing to do'
      : recycled.length === 0
        ? `Would free ${size(sum(forever))} from ${count(forever.length)}`
        : forever.length === 0
          ? `Would send ${count(recycled.length)}, ${size(sum(recycled))}, to the Recycle Bin`
          : `Would free ${size(sum(forever))} and send ${size(sum(recycled))} to the Recycle Bin`;
  const action =
    recycled.length === 0
      ? `Delete ${count(included.length)} permanently`
      : forever.length === 0
        ? `Send ${count(included.length)} to the Recycle Bin`
        : `Go ahead with ${count(included.length)}`;
  const shownSkipped = showAllSkipped ? skipped : skipped.slice(0, FIRST_SKIPPED);

  return (
    <div className="flex max-w-[860px] flex-col gap-5">
      <header className="flex flex-col gap-1">
        {crumbs}
        <h1 className="m-0 font-display text-title">{title}</h1>
        <span className="text-muted">Found just now. Nothing has been changed yet.</span>
      </header>

      {warnings.map((warning) => (
        <Card key={warning} className="flex items-start gap-2.5 border-warn/60 p-4">
          <TriangleAlert className="mt-0.5 size-4 shrink-0 text-warn" />
          <span>{warning}</span>
        </Card>
      ))}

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
          <div className="max-h-[min(55vh,520px)] overflow-y-auto">
            {shown.map((item, index) => (
              <ItemRow
                key={item.path ? rowKey(item) : index}
                item={item}
                kept={!!item.path && kept.has(rowKey(item))}
                isProtected={!!item.path && protectedPaths.has(item.path)}
                onKeep={(yes) => item.path && keep([rowKey(item)], yes)}
                onNeverTouch={item.path && item.stepType !== 'emptyRecycleBin' ? () => void neverTouch(item.path!) : undefined}
              />
            ))}
          </div>
          {hidden.length > 0 && (
            <div className="flex items-center justify-between border-t border-line px-4 py-2.5">
              <span className="text-caption text-muted">
                {showAll
                  ? `All ${items.length} items. The list scrolls.`
                  : `${hidden.length} smaller ${hidden.length === 1 ? 'item' : 'items'}, ${size(hidden.reduce((s, i) => s + i.bytes, 0))}`}
              </span>
              <Button size="sm" variant="quiet" onClick={() => setShowAll(!showAll)}>
                {showAll ? 'Show fewer' : `Show all ${items.length}`}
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
          <div className="flex max-h-60 flex-col gap-1.5 overflow-y-auto">
            {shownSkipped.map((item, index) => (
              <span key={index} className="text-caption text-soft">
                <span data-selectable className="font-mono text-code">
                  {item.path ?? 'An item'}
                </span>{' '}
                · {item.why}
              </span>
            ))}
          </div>
          {skipped.length > FIRST_SKIPPED && (
            <Button size="sm" variant="quiet" className="self-start" onClick={() => setShowAllSkipped(!showAllSkipped)}>
              {showAllSkipped ? 'Show fewer' : `Show all ${skipped.length}`}
            </Button>
          )}
        </Card>
      )}

      {problem && <p className="m-0 text-danger-text">{problem}</p>}

      {/* Stays in view at the foot of the window however long the page is. The main area has 24px padding, which a sticky edge counts from, so it sits 24px lower to cover it. */}
      <footer className="sticky -bottom-6 -mb-6 flex items-center gap-2 border-t border-line bg-page py-3">
        {items.length > 0 ? (
          <Button variant={forever.length > 0 ? 'danger' : 'main'} disabled={working || included.length === 0} onClick={() => void approve()}>
            {working ? 'Working…' : action}
          </Button>
        ) : null}
        <Button onClick={() => go({ page: 'tasks' })}>Close</Button>
      </footer>
    </div>
  );
}

function ItemRow({
  item,
  kept,
  isProtected,
  onKeep,
  onNeverTouch,
}: {
  item: Row;
  kept: boolean;
  isProtected: boolean;
  onKeep: (keep: boolean) => void;
  onNeverTouch?: () => void;
}) {
  const [folder, name] = splitPath(item.path ?? item.detail ?? '');
  const when = item.stepType === 'emptyRecycleBin' ? 'Deleted' : 'Last changed';
  return (
    <div className="group flex items-center gap-3 border-b border-line px-4 py-2.5 last:border-b-0">
      <Checkbox checked={!kept} onCheckedChange={(on) => onKeep(!on)} label={`Include ${item.path ?? ''}`} />
      <div className={kept ? 'flex min-w-0 flex-1 flex-col opacity-50' : 'flex min-w-0 flex-1 flex-col'}>
        <span data-selectable className="truncate font-mono text-code" title={item.path ?? undefined}>
          <span className="text-muted">{folder}</span>
          {name}
        </span>
        <span className="text-caption text-muted">
          {item.modified && `${when} ${age(item.modified)} ago`}
          {item.change === 'toRecycleBin' && ' · to the Recycle Bin'}
          {item.change === 'move' && item.to && ` · to ${item.to}`}
        </span>
      </div>
      {isProtected ? (
        <span className="flex items-center gap-1 text-caption text-action-text">
          <ShieldCheck className="size-3.5" /> Never touched
        </span>
      ) : (
        onNeverTouch && (
          <Button
            size="sm"
            variant="quiet"
            className="opacity-0 group-focus-within:opacity-100 group-hover:opacity-100"
            onClick={onNeverTouch}
          >
            Never touch
          </Button>
        )
      )}
      <span className="w-16 text-right text-soft tabular-nums">{item.bytes > 0 ? size(item.bytes) : ''}</span>
    </div>
  );
}

/** "D:\Projects\shop-app\" and "node_modules", so the last part can stand out. */
function splitPath(path: string): [string, string] {
  const cut = Math.max(path.lastIndexOf('\\'), path.lastIndexOf('/'));
  return cut < 0 ? ['', path] : [path.slice(0, cut + 1), path.slice(cut + 1)];
}
