import { Pencil, Play, Plus, Square, TriangleAlert } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';

import { Dialog } from '@/components/Dialog';
import { RunStatusIcon } from '@/components/RunStatus';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { Switch } from '@/components/ui/switch';
import { api, errorText, onRunsChanged } from '@/lib/api';
import { size, when, whenText } from '@/lib/format';
import { useModules } from '@/lib/modules';
import { useNav } from '@/lib/nav';
import { actionsByKind, iconFor, ownerOf } from '@/lib/owners';
import type { TaskPlan, TaskView } from '@/lib/types';
import { cn } from '@/lib/utils';

type Notice = { taskId: number; text: string; error?: boolean };

export function Tasks() {
  const { go } = useNav();
  const { modules } = useModules();
  const [tasks, setTasks] = useState<TaskView[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [tab, setTab] = useState('all');
  const [notice, setNotice] = useState<Notice | null>(null);
  const [asking, setAsking] = useState<{ task: TaskView; plan: TaskPlan } | null>(null);
  const [starting, setStarting] = useState<number | null>(null);

  const load = useCallback(() => {
    api.tasks().then(
      (list) => {
        setTasks(list);
        setProblem(null);
      },
      (error) => setProblem(errorText(error)),
    );
  }, []);

  useEffect(() => {
    load();
    return onRunsChanged(load);
  }, [load]);

  async function runNow(task: TaskView, confirmed = false) {
    setNotice(null);
    setStarting(task.id);
    try {
      const result = await api.run(task.id, { confirmed });
      if (result.result === 'needsPreview') go({ page: 'preview', taskId: task.id });
      else if (result.result === 'needsConfirm') setAsking({ task, plan: result.plan });
      else {
        const { run } = result;
        const freed = run.freedBytes > 0 ? ` Freed ${size(run.freedBytes)}.` : '';
        setNotice({ taskId: task.id, text: `${run.summary ?? 'Done'}.${freed}`, error: run.outcome === 'failed' });
      }
    } catch (error) {
      setNotice({ taskId: task.id, text: errorText(error), error: true });
    } finally {
      setStarting(null);
      load();
    }
  }

  async function setEnabled(task: TaskView, enabled: boolean) {
    try {
      await api.setEnabled(task.id, enabled);
    } catch (error) {
      setNotice({ taskId: task.id, text: errorText(error), error: true });
    }
    load();
  }

  const actions = actionsByKind(modules);
  const owned = (tasks ?? []).map((task) => ({ task, owner: ownerOf(task.recipe, modules) }));
  const tabs = [
    { id: 'all', label: 'All', count: owned.length },
    ...modules
      .map((module) => ({ id: module.id, label: module.name, count: owned.filter((t) => t.owner?.id === module.id).length }))
      .filter((t) => t.count > 0),
  ];
  const shown = owned.filter(({ owner }) => tab === 'all' || owner?.id === tab);

  return (
    <div className="flex max-w-[960px] flex-col gap-5">
      <header className="flex items-end gap-4">
        <div className="flex flex-1 flex-col gap-1">
          <h1 className="m-0 font-display text-title">Tasks</h1>
          <span className="text-muted">Each task says when it runs, what must be true, and what it does.</span>
        </div>
        <Button variant="main" onClick={() => go({ page: 'task-edit', taskId: null })}>
          <Plus /> New task
        </Button>
      </header>

      {problem && <p className="m-0 text-danger-text">{problem}</p>}

      {tasks && tasks.length === 0 && (
        <Card className="flex flex-col items-start gap-2 p-6">
          <h2 className="m-0 text-subtitle">No tasks yet</h2>
          <p className="m-0 max-w-[560px] text-soft">
            A task is a When, an If and a Do: "Sundays at 21:00, if it's plugged in, clear the Temp folder". The first
            time a task would delete anything, you see a preview first.
          </p>
          <Button variant="main" className="mt-2" onClick={() => go({ page: 'task-edit', taskId: null })}>
            <Plus /> New task
          </Button>
        </Card>
      )}

      {tasks && tasks.length > 0 && (
        <>
          <nav role="tablist" aria-label="Tasks by module" className="flex gap-5 border-b border-line">
            {tabs.map((t) => (
              <button
                key={t.id}
                role="tab"
                aria-selected={tab === t.id}
                onClick={() => setTab(t.id)}
                className={cn(
                  '-mb-px border-b-2 pb-2 text-body',
                  tab === t.id ? 'border-ink font-semibold text-ink' : 'border-transparent text-muted hover:text-ink',
                )}
              >
                {t.label} <span className="text-caption text-muted">{t.count}</span>
              </button>
            ))}
          </nav>

          <Card className="overflow-hidden">
            {shown.map(({ task, owner }) => (
              <TaskRow
                key={task.id}
                task={task}
                ownerId={owner?.id}
                needsPreview={!task.previewApproved && !!task.recipe?.do.some((step) => actions.get(step.type)?.guard === 'preview')}
                starting={starting === task.id}
                notice={notice?.taskId === task.id ? notice : null}
                onRun={() => void runNow(task)}
                onStop={() => void api.stop(task.id).then(load)}
                onEdit={() => go({ page: 'task-edit', taskId: task.id })}
                onEnabled={(on) => void setEnabled(task, on)}
              />
            ))}
          </Card>
        </>
      )}

      {asking && (
        <Dialog
          title={`Run "${asking.task.name}" now?`}
          onClose={() => setAsking(null)}
          actions={
            <>
              <Button onClick={() => setAsking(null)}>Cancel</Button>
              <Button
                variant="danger"
                onClick={() => {
                  const task = asking.task;
                  setAsking(null);
                  void runNow(task, true);
                }}
              >
                Yes, {asking.plan.steps.map((s) => s.name.toLowerCase()).join(' and ')}
              </Button>
            </>
          }
        >
          This ends what you're working on. Save anything open first.
        </Dialog>
      )}
    </div>
  );
}

type TaskRowProps = {
  task: TaskView;
  ownerId?: string;
  needsPreview: boolean;
  starting: boolean;
  notice: Notice | null;
  onRun: () => void;
  onStop: () => void;
  onEdit: () => void;
  onEnabled: (on: boolean) => void;
};

function TaskRow({ task, ownerId, needsPreview, starting, notice, onRun, onStop, onEdit, onEnabled }: TaskRowProps) {
  const Icon = iconFor(ownerId);
  const recipe = task.recipe;
  const running = task.busy || starting;
  const last = task.lastRun;

  return (
    <div className={cn('flex items-start gap-3.5 border-b border-line px-4 py-3 last:border-b-0', !task.enabled && 'opacity-70')}>
      <span className="mt-0.5 grid size-9 shrink-0 place-items-center bg-raised cut-sm">
        <Icon className="size-[18px] text-soft" />
      </span>
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span className="font-semibold">{task.name}</span>
        <span className="text-caption text-soft">{recipe ? whenText(recipe.when, recipe.if) : 'This task can’t be read.'}</span>
        <span className="flex items-center gap-1.5 text-caption text-muted">
          {running ? (
            <>
              <RunStatusIcon run={{ ...(last ?? emptyRun), outcome: null }} className="size-3.5" /> Running…
            </>
          ) : (
            <>
              <RunStatusIcon run={last} className="size-3.5" />
              {last
                ? `${when(last.startedAt)}. ${sentence(last.summary)}${last.freedBytes > 0 ? ` Freed ${size(last.freedBytes)}.` : ''}`
                : needsPreview
                  ? 'Not run yet. You see a preview first.'
                  : 'Not run yet.'}
            </>
          )}
        </span>
        {task.enabled && task.nextRun && !running && (
          <span className="text-caption text-muted">Next: {when(task.nextRun)}</span>
        )}
        {task.problem && (
          <span className="mt-1 flex items-start gap-1.5 text-caption text-warn">
            <TriangleAlert className="mt-px size-3.5 shrink-0" /> {task.problem}
          </span>
        )}
        {notice && (
          <span className={cn('mt-1 text-caption', notice.error ? 'text-danger-text' : 'text-action-text')}>{notice.text}</span>
        )}
      </div>
      <div className="flex shrink-0 items-center gap-2">
        {running ? (
          <Button size="sm" onClick={onStop}>
            <Square /> Stop
          </Button>
        ) : (
          <Button size="sm" onClick={onRun} disabled={!recipe}>
            <Play /> Run now
          </Button>
        )}
        <Button size="sm" variant="quiet" onClick={onEdit} aria-label={`Edit ${task.name}`}>
          <Pencil /> Edit
        </Button>
        <Switch label={`${task.name} on`} checked={task.enabled} onCheckedChange={onEnabled} />
      </div>
    </div>
  );
}

/** A summary as a sentence, with one full stop. */
function sentence(text: string | null) {
  if (!text) return '';
  return /[.!?]$/.test(text) ? text : `${text}.`;
}

const emptyRun = {
  id: 0,
  taskId: null,
  taskName: null,
  startedBy: 'button',
  startedAt: '',
  finishedAt: null,
  outcome: null,
  freedBytes: 0,
  changedBytes: 0,
  summary: null,
} as const;
