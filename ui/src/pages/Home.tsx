import { HardDrive, LoaderCircle, Play, TriangleAlert } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';

import { FreedChart } from '@/components/FreedChart';
import { Group, Page, PageHeader, Row } from '@/components/Layout';
import { PauseBanner, usePause } from '@/components/Pause';
import { PowerActions } from '@/components/PowerActions';
import { RunStatusIcon } from '@/components/RunStatus';
import { RunsLine } from '@/components/RunsLine';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { api, errorText, onRunsChanged, type DriveSpace } from '@/lib/api';
import { size, when } from '@/lib/format';
import { useModules } from '@/lib/modules';
import { useNav } from '@/lib/nav';
import { iconFor, ownerOf } from '@/lib/owners';
import type { RunRow, TaskView } from '@/lib/types';
import { sentence, useRun } from '@/lib/useRun';
import { cn } from '@/lib/utils';

const monthName = new Intl.DateTimeFormat('en-GB', { month: 'long' });

/** How many tasks and runs the two lists show. */
const SHOWN = 5;

/** Home: how much room the drive has, what Handyman freed, what runs next and what ran last. */
export function Home() {
  const { go } = useNav();
  const { modules } = useModules();
  const [tasks, setTasks] = useState<TaskView[] | null>(null);
  const [runs, setRuns] = useState<RunRow[] | null>(null);
  const [weeks, setWeeks] = useState<number[] | null>(null);
  const [month, setMonth] = useState<number | null>(null);
  const [drive, setDrive] = useState<DriveSpace | null | undefined>(undefined);
  const [problem, setProblem] = useState<string | null>(null);

  const load = useCallback(() => {
    const fail = (error: unknown) => setProblem(errorText(error));
    api.tasks().then(setTasks, fail);
    api.runs(undefined, SHOWN).then(setRuns, fail);
    api.totals().then((totals) => {
      setWeeks(totals.freedByWeek);
      setMonth(totals.freedThisMonth);
    }, fail);
    api.driveSpace().then(setDrive, () => setDrive(null));
  }, []);

  useEffect(() => {
    load();
    return onRunsChanged(load);
  }, [load]);

  const { run, starting, notice } = useRun(load);
  const paused = usePause();

  const on = (tasks ?? []).filter((task) => task.enabled);
  const waiting = (tasks ?? []).filter((task) => task.waiting);
  // Scheduled tasks by when they run next, then the rest by name.
  const next = [...on]
    .sort((a, b) => (a.nextRun && b.nextRun ? a.nextRun.localeCompare(b.nextRun) : a.nextRun ? -1 : b.nextRun ? 1 : a.name.localeCompare(b.name)))
    .slice(0, SHOWN);

  return (
    <Page>
      <PageHeader
        title="Home"
        description={
          tasks === null
            ? ' '
            : on.length === 0
              ? 'No task is on yet. Turn one on in Tasks and it runs in the background.'
              : paused.pause?.how
                ? `${on.length} of ${tasks.length} tasks are on, and they're paused.`
                : `Running in the background. ${on.length} of ${tasks.length} tasks are on, and each one ends with a notification.`
        }
      />

      {problem && <p className="m-0 text-danger-text">{problem}</p>}

      <PauseBanner pause={paused.pause} onResume={() => paused.set('off')} />

      {waiting.map((task) => (
        <Card key={task.id} className="flex items-center gap-3 border-warn/50 px-4 py-3">
          <TriangleAlert className="size-5 shrink-0 text-warn" strokeWidth={1.5} aria-hidden />
          <div className="flex min-w-0 flex-1 flex-col">
            <span className="text-ink">{task.name} is waiting for you</span>
            <span className="text-caption text-muted">{task.waiting}</span>
          </div>
          <Button onClick={() => go({ page: 'check', taskId: task.id })}>Check it</Button>
        </Card>
      ))}

      <Card className="grid grid-cols-1 gap-8 p-6 min-[1100px]:grid-cols-[minmax(0,5fr)_1px_minmax(0,7fr)]">
        <div className="flex flex-col gap-6">
          <DriveMeter drive={drive} />
          {month !== null && (
            <div className="mt-auto flex flex-col border-t border-line pt-4">
              <span className="text-caption text-muted">Freed in {monthName.format(new Date())}</span>
              <span className="font-display text-subtitle">{month > 0 ? size(month) : 'Nothing yet'}</span>
            </div>
          )}
        </div>
        <span className="hidden bg-line min-[1100px]:block" aria-hidden />
        <section className="flex flex-col gap-4">
          <div className="flex flex-col">
            <h2 className="m-0 text-body font-semibold">Space freed by Handyman</h2>
            <span className="text-caption text-muted">
              {weeks
                ? `Last 8 weeks · ${size(weeks.reduce((sum, week) => sum + week, 0))} in all`
                : 'Last 8 weeks'}
            </span>
          </div>
          {weeks && <FreedChart weeks={weeks} />}
        </section>
      </Card>

      <PowerActions />

      <div className="grid grid-cols-1 gap-8 min-[1100px]:grid-cols-2">
        <Group title="Coming up" actions={<Button size="sm" variant="quiet" onClick={() => go({ page: 'tasks' })}>All tasks</Button>}>
          {tasks !== null && next.length === 0 && (
            <Row title="Nothing is on" description="Turn on a ready-made task, or make your own, in Tasks." />
          )}
          {next.map((task) => {
            const busy = task.busy || starting.has(task.id);
            const mine = notice?.taskId === task.id ? notice : null;
            return (
              <Row
                key={task.id}
                icon={iconFor(ownerOf(task.recipe, modules)?.id)}
                title={task.name}
                description={
                  mine ? (
                    <span className={mine.error ? 'text-danger-text' : 'text-action-text'}>{mine.text}</span>
                  ) : busy ? (
                    'Running…'
                  ) : task.recipe ? (
                    <RunsLine recipe={task.recipe} nextRun={task.nextRun} />
                  ) : undefined
                }
                onClick={() => go({ page: 'task', taskId: task.id })}
              >
                <Button size="sm" disabled={busy} aria-label={`Run ${task.name} now`} onClick={() => void run(task)}>
                  {busy ? <LoaderCircle className="animate-spin" /> : <Play />}
                  {busy ? 'Running' : 'Run'}
                </Button>
              </Row>
            );
          })}
        </Group>

        <Group title="Recent activity" actions={<Button size="sm" variant="quiet" onClick={() => go({ page: 'activity' })}>All activity</Button>}>
          {runs?.length === 0 && <Row title="Nothing has run yet" description="When a task runs, what it did shows here." />}
          {runs?.map((item) => (
            <Row
              key={item.id}
              title={
                <span className="flex items-center gap-2">
                  <RunStatusIcon run={item} />
                  {item.taskName ?? 'A deleted task'}
                </span>
              }
              description={`${when(item.startedAt)} · ${item.outcome === null ? 'Running…' : sentence(item.summary)}`}
              onClick={() => go({ page: 'activity' })}
            >
              {item.freedBytes > 0 && <span className="text-soft tabular-nums">{size(item.freedBytes)}</span>}
            </Row>
          ))}
        </Group>
      </div>
    </Page>
  );
}

/** Below these shares of free space, the drive counts as low, then as nearly full. */
const LOW = 0.1;
const NEARLY_FULL = 0.05;

/** The Windows drive: free space as a figure, and used space as a bar that turns Amber, then Brick, as it fills. */
function DriveMeter({ drive }: { drive: DriveSpace | null | undefined }) {
  if (drive === undefined) return <section className="min-h-[140px]" />;
  if (drive === null) {
    return (
      <section className="flex flex-col gap-2">
        <h2 className="m-0 flex items-center gap-2 text-body font-semibold">
          <HardDrive className="size-5 text-soft" strokeWidth={1.5} aria-hidden /> Local disk
        </h2>
        <p className="m-0 text-soft">Windows didn't say how much space is free.</p>
      </section>
    );
  }
  const used = drive.totalBytes - drive.freeBytes;
  const share = drive.totalBytes > 0 ? used / drive.totalBytes : 0;
  const free = 1 - share;
  const level = free < NEARLY_FULL ? 'full' : free < LOW ? 'low' : 'ok';
  return (
    <section className="flex flex-col gap-4">
      <h2 className="m-0 flex items-center gap-2 text-body font-semibold">
        <HardDrive className="size-5 text-soft" strokeWidth={1.5} aria-hidden /> Local disk ({drive.drive})
      </h2>
      <div className="flex flex-col gap-1">
        <span className="flex items-baseline gap-2">
          <span className="font-display text-number">{size(drive.freeBytes)}</span>
          <span className="text-soft">free of {size(drive.totalBytes)}</span>
        </span>
      </div>
      <div
        role="meter"
        aria-label={`Space used on ${drive.drive}`}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(share * 100)}
        className={cn(
          'h-2 overflow-hidden rounded-full',
          level === 'ok' ? 'bg-action-tint' : level === 'low' ? 'bg-warn-tint' : 'bg-danger-tint',
        )}
      >
        <span
          className={cn(
            'block h-full rounded-full',
            level === 'ok' ? 'bg-chart-now' : level === 'low' ? 'bg-warn' : 'bg-danger-text',
          )}
          style={{ width: `${Math.max(1, share * 100)}%` }}
        />
      </div>
      <div className="flex justify-between text-caption text-muted tabular-nums">
        <span>{size(used)} used</span>
        <span>{Math.round(share * 100)}% full</span>
      </div>
      {level !== 'ok' && (
        <p className={cn('m-0 flex items-start gap-2 text-caption', level === 'low' ? 'text-warn' : 'text-danger-text')}>
          <TriangleAlert className="mt-px size-4 shrink-0" strokeWidth={1.5} aria-hidden />
          {level === 'low'
            ? 'Running low on space. Clearing old Downloads and emptying the Recycle Bin usually frees the most.'
            : 'Nearly full. Windows slows down and updates can fail. Empty the Recycle Bin and clear old Downloads now.'}
        </p>
      )}
    </section>
  );
}
