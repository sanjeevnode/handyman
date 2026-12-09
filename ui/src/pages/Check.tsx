import { CircleCheck, ShieldCheck, TriangleAlert } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';

import { Group, Page, PageHeader, Row } from '@/components/Layout';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { api, errorText } from '@/lib/api';
import { age, moveTarget, size } from '@/lib/format';
import { useNav } from '@/lib/nav';
import type { PlanItem, RunRow, TaskPlan } from '@/lib/types';
import { sentence } from '@/lib/useRun';

/** How many items show before "Show all". */
const FIRST = 10;
/** How many left-alone items show before "Show all". */
const FIRST_SKIPPED = 5;

type Item = PlanItem & { stepType: string };

/** One item. The time tells apart two items at the same path, such as a file in the Recycle Bin twice. */
const itemKey = (item: PlanItem) => `${item.path ?? ''}\n${item.modified ?? ''}`;

const count = (n: number) => `${n.toLocaleString('en-GB')} ${n === 1 ? 'item' : 'items'}`;

/**
 * What a task would do, before it changes anything. Opens when a run is held because it is
 * much bigger than usual, or when asked from a task's screen. Untick an item to keep it;
 * going ahead acts on exactly what is listed, less what was unticked.
 */
export function Check({ taskId }: { taskId: number }) {
  const { go } = useNav();
  const [plan, setPlan] = useState<TaskPlan | null>(null);
  const [held, setHeld] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [kept, setKept] = useState<Set<string>>(new Set());
  const [guarded, setGuarded] = useState<Set<string>>(new Set());
  const [showAll, setShowAll] = useState(false);
  const [showAllSkipped, setShowAllSkipped] = useState(false);
  const [working, setWorking] = useState(false);
  const [done, setDone] = useState<RunRow | null>(null);

  useEffect(() => {
    api
      .waitingPreview(taskId)
      .then((waiting) => {
        setHeld(!!waiting);
        return waiting ?? api.preview(taskId);
      })
      .then(setPlan, (error) => setProblem(errorText(error)));
  }, [taskId]);

  const items: Item[] = useMemo(
    () =>
      (plan?.steps.flatMap((step) => step.items.map((item) => ({ ...item, stepType: step.step.type }))) ?? [])
        .slice()
        .sort((a, b) => b.bytes - a.bytes),
    [plan],
  );
  const skipped = plan?.steps.flatMap((step) => step.skipped) ?? [];
  const warnings = [plan?.warning, ...(plan?.steps.map((step) => step.warning) ?? [])].filter(Boolean) as string[];
  const included = items.filter((item) => !item.path || !kept.has(itemKey(item)));
  const forever = included.filter((item) => item.change === 'deleteForever');
  const recycled = included.filter((item) => item.change === 'toRecycleBin');
  const moved = included.filter((item) => item.change === 'move');
  const sum = (list: Item[]) => list.reduce((total, item) => total + item.bytes, 0);

  const keep = (keys: string[], yes: boolean) =>
    setKept((current) => {
      const next = new Set(current);
      for (const key of keys) {
        if (yes) next.add(key);
        else next.delete(key);
      }
      return next;
    });

  async function neverTouch(path: string) {
    setProblem(null);
    try {
      await api.neverTouch.add(path);
      setGuarded((current) => new Set(current).add(path));
      keep(items.filter((item) => item.path === path).map(itemKey), true);
    } catch (error) {
      setProblem(errorText(error));
    }
  }

  async function goAhead() {
    setWorking(true);
    setProblem(null);
    try {
      const keepList = items.filter((item) => item.path && kept.has(itemKey(item))).map((item) => ({ path: item.path!, modified: item.modified ?? null }));
      const result = await api.run(taskId, { approve: { keep: keepList } });
      if (result.result === 'recorded') setDone(result.run);
      else setProblem('It still needs your answer. Open the task again.');
    } catch (error) {
      setProblem(errorText(error));
    } finally {
      setWorking(false);
    }
  }

  const back = { label: 'Tasks', onClick: () => go({ page: 'tasks' }) };

  if (done) {
    return (
      <Page>
        <PageHeader back={back} title={done.outcome === 'done' ? 'Done' : 'Finished'} description={plan?.taskName} />
        <Card className="flex items-start gap-4 p-6">
          <CircleCheck className="size-6 shrink-0 text-action-text" strokeWidth={1.5} aria-hidden />
          <div className="flex flex-col gap-1">
            <span className="text-ink">
              {sentence(done.summary)}
              {done.freedBytes > 0 && ` Freed ${size(done.freedBytes)}.`}
            </span>
            <span className="text-caption text-muted">
              Every change is in Activity. Next time it runs on its own as usual.
            </span>
            <div className="mt-3 flex gap-2">
              <Button variant="main" onClick={() => go({ page: 'activity' })}>
                See what it did
              </Button>
              <Button onClick={() => go({ page: 'tasks' })}>Back to Tasks</Button>
            </div>
          </div>
        </Card>
      </Page>
    );
  }

  if (!plan) {
    return (
      <Page>
        <PageHeader back={back} title="Checking" />
        <p className={problem ? 'm-0 text-danger-text' : 'm-0 text-muted'}>{problem ?? 'Looking. Nothing is changed while it looks.'}</p>
      </Page>
    );
  }

  const parts = [
    forever.length > 0 && `delete ${count(forever.length)} for good, freeing ${size(sum(forever))}`,
    recycled.length > 0 && `send ${count(recycled.length)}, ${size(sum(recycled))}, to the Recycle Bin`,
    moved.length > 0 && `move ${count(moved.length)}`,
  ].filter(Boolean) as string[];
  const description =
    items.length === 0
      ? 'There is nothing to clear right now.'
      : `It would ${parts.join(' and ')}. Nothing has been changed yet.`;
  // The button says exactly what happens.
  const action =
    included.length === 0
      ? 'Nothing ticked'
      : recycled.length === 0 && moved.length === 0
        ? `Delete ${count(forever.length)} for good`
        : forever.length === 0 && moved.length === 0
          ? `Send ${count(recycled.length)} to the Recycle Bin`
          : forever.length === 0 && recycled.length === 0
            ? `Move ${count(moved.length)}`
            : `Clear ${count(included.length)}`;

  const shown = showAll ? items : items.slice(0, FIRST);
  const hidden = items.slice(FIRST);
  const shownSkipped = showAllSkipped ? skipped : skipped.slice(0, FIRST_SKIPPED);

  return (
    <Page className="pb-0">
      <PageHeader back={back} title={held ? `Check ${plan.taskName}` : `What ${plan.taskName} finds`} description={description} />

      {warnings.map((warning) => (
        <Card key={warning} className="flex items-start gap-3 border-warn/50 px-4 py-3">
          <TriangleAlert className="mt-0.5 size-5 shrink-0 text-warn" strokeWidth={1.5} aria-hidden />
          <span className="text-ink">{warning}</span>
        </Card>
      ))}

      {items.length > 0 && (
        <Group
          title={plan.steps.map((step) => step.name).join(', then ')}
          description="Biggest first. Untick anything to keep it."
          actions={
            items.length > 1 && (
              <Button size="sm" variant="quiet" onClick={() => keep(items.filter((i) => i.path).map(itemKey), kept.size === 0)}>
                {kept.size === 0 ? 'Untick all' : 'Tick all'}
              </Button>
            )
          }
        >
          <div className="max-h-[min(52vh,560px)] overflow-y-auto overscroll-contain">
            {shown.map((item, index) => (
              <ItemRow
                key={item.path ? itemKey(item) : index}
                item={item}
                kept={!!item.path && kept.has(itemKey(item))}
                isGuarded={!!item.path && guarded.has(item.path)}
                onKeep={(yes) => item.path && keep([itemKey(item)], yes)}
                onNeverTouch={item.path && item.stepType !== 'emptyRecycleBin' ? () => void neverTouch(item.path!) : undefined}
              />
            ))}
          </div>
          {hidden.length > 0 && (
            <div className="flex items-center justify-between border-t border-line px-4 py-2.5">
              <span className="text-caption text-muted">
                {showAll ? `All ${count(items.length)}. The list scrolls.` : `${hidden.length.toLocaleString('en-GB')} smaller, ${size(sum(hidden))} in all`}
              </span>
              <Button size="sm" variant="quiet" onClick={() => setShowAll(!showAll)}>
                {showAll ? 'Show fewer' : `Show all ${items.length.toLocaleString('en-GB')}`}
              </Button>
            </div>
          )}
        </Group>
      )}

      {skipped.length > 0 && (
        <Group title="Left alone" description="Handyman's safety rules keep these as they are.">
          {shownSkipped.map((item, index) => (
            <Row
              key={index}
              title={
                <span data-selectable className="font-mono text-code break-all">
                  {item.path ?? 'An item'}
                </span>
              }
              description={item.why}
            />
          ))}
          {skipped.length > FIRST_SKIPPED && (
            <div className="flex justify-end border-t border-line px-4 py-2.5">
              <Button size="sm" variant="quiet" onClick={() => setShowAllSkipped(!showAllSkipped)}>
                {showAllSkipped ? 'Show fewer' : `Show all ${skipped.length}`}
              </Button>
            </div>
          )}
        </Group>
      )}

      {problem && <p className="m-0 text-danger-text">{problem}</p>}

      <footer className="sticky bottom-0 z-10 -mx-8 flex items-center gap-2 border-t border-line bg-page px-8 py-4">
        {items.length > 0 && (
          <Button
            variant={forever.length > 0 ? 'danger' : 'main'}
            disabled={working || included.length === 0}
            onClick={() => void goAhead()}
          >
            {working ? 'Working…' : action}
          </Button>
        )}
        <Button onClick={() => go({ page: 'tasks' })}>{items.length > 0 ? 'Not now' : 'Close'}</Button>
        {items.length > 0 && included.length > 0 && (
          <span className="ml-2 text-caption text-muted">
            {forever.length > 0
              ? "Deleted for good can't be undone."
              : recycled.length > 0
                ? 'You can put them back from Activity for 30 days, or from the Recycle Bin.'
                : 'You can undo each move from Activity for 30 days.'}
          </span>
        )}
      </footer>
    </Page>
  );
}

function ItemRow({
  item,
  kept,
  isGuarded,
  onKeep,
  onNeverTouch,
}: {
  item: Item;
  kept: boolean;
  isGuarded: boolean;
  onKeep: (keep: boolean) => void;
  onNeverTouch?: () => void;
}) {
  const [folder, name] = splitPath(item.path ?? item.detail ?? '');
  const changed =
    item.stepType === 'emptyRecycleBin' ? 'Deleted' : item.stepType === 'cleanProjectFolders' ? 'Project last changed' : 'Last changed';
  // With a path, the detail is a note on the item, such as how a build folder comes back.
  const note = item.path && item.detail ? item.detail.replace(/\.$/, '') : null;
  return (
    <div className="group flex min-h-14 items-center gap-4 border-b border-line px-4 py-2 last:border-b-0">
      <Checkbox checked={!kept} onCheckedChange={(on) => onKeep(!on)} label={`Include ${item.path ?? ''}`} />
      <div className={kept ? 'flex min-w-0 flex-1 flex-col opacity-50' : 'flex min-w-0 flex-1 flex-col'}>
        <span data-selectable className="truncate font-mono text-code" title={item.path ?? undefined}>
          <span className="text-muted">{folder}</span>
          {name}
        </span>
        <span className="text-caption text-muted">
          {item.modified && `${changed} ${age(item.modified)} ago`}
          {item.change === 'toRecycleBin' && ' · to the Recycle Bin'}
          {item.change === 'move' && item.to && ` · to ${moveTarget(item.path, item.to)}`}
          {note && `${item.modified ? ' · ' : ''}${note}`}
        </span>
      </div>
      {isGuarded ? (
        <span className="flex items-center gap-1 text-caption text-action-text">
          <ShieldCheck className="size-3.5" aria-hidden /> Never touched
        </span>
      ) : (
        onNeverTouch && (
          <Button size="sm" variant="quiet" className="opacity-0 group-focus-within:opacity-100 group-hover:opacity-100" onClick={onNeverTouch}>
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
