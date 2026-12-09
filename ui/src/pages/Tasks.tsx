import { FileInput, LoaderCircle, Play, Plus, Square, TriangleAlert } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';

import { ImportDialog } from '@/components/ImportDialog';
import { Group, Page, PageHeader, Row } from '@/components/Layout';
import { PauseBanner, PauseMenu, usePause } from '@/components/Pause';
import { RunStatusIcon } from '@/components/RunStatus';
import { RunsLine } from '@/components/RunsLine';
import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';
import { api, errorText, onRunsChanged } from '@/lib/api';
import { doesText } from '@/lib/describe';
import { size, when } from '@/lib/format';
import { useModules } from '@/lib/modules';
import { useNav } from '@/lib/nav';
import { iconFor, ownerOf } from '@/lib/owners';
import type { ImportView, TaskView } from '@/lib/types';
import { sentence, useRun, type RunNotice } from '@/lib/useRun';

/** Every task: the ready-made ones Handyman made, then the user's own. */
export function Tasks() {
  const { go } = useNav();
  const [tasks, setTasks] = useState<TaskView[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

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

  const { run, starting, notice } = useRun(load);
  const paused = usePause();
  const [importing, setImporting] = useState<ImportView | null>(null);

  async function openRecipe() {
    setProblem(null);
    try {
      setImporting(await api.files.openTask());
    } catch (error) {
      setProblem(errorText(error));
    }
  }

  async function setEnabled(task: TaskView, enabled: boolean) {
    setTasks((list) => list?.map((t) => (t.id === task.id ? { ...t, enabled } : t)) ?? null);
    try {
      await api.setEnabled(task.id, enabled);
    } catch (error) {
      setProblem(errorText(error));
    }
    load();
  }

  const ready = (tasks ?? []).filter((task) => task.recipe?.builtin);
  const own = (tasks ?? []).filter((task) => !task.recipe?.builtin);
  const row = (task: TaskView) => (
    <TaskRow
      key={task.id}
      task={task}
      busy={task.busy || starting.has(task.id)}
      notice={notice?.taskId === task.id ? notice : null}
      onOpen={() => go({ page: 'task', taskId: task.id })}
      onCheck={() => go({ page: 'check', taskId: task.id })}
      onRun={() => void run(task)}
      onStop={() => void api.stop(task.id).then(load)}
      onEnabled={(on) => void setEnabled(task, on)}
    />
  );

  return (
    <Page>
      <PageHeader
        title="Tasks"
        description="Chores Handyman does in the background, even with this window closed. Each one ends with a notification."
        actions={
          <>
            {paused.pause && !paused.pause.how && <PauseMenu onPause={paused.set} />}
            <Button title="Add a task from a recipe file someone shared" onClick={() => void openRecipe()}>
              <FileInput /> Import
            </Button>
            <Button variant="main" onClick={() => go({ page: 'task', taskId: null })}>
              <Plus /> New task
            </Button>
          </>
        }
      />

      <PauseBanner pause={paused.pause} onResume={() => paused.set('off')} />
      {problem && <p className="m-0 text-danger-text">{problem}</p>}
      {paused.problem && <p className="m-0 text-danger-text">{paused.problem}</p>}
      {tasks === null && !problem && <p className="m-0 text-muted">Loading…</p>}

      {ready.length > 0 && (
        <Group title="Ready-made" description="Set up by Handyman. Turn on the ones you want, or open one to change when it runs.">
          {ready.map(row)}
        </Group>
      )}

      {tasks !== null && (
        <Group title="Your tasks" description="Your own steps, on your own schedule or keyboard shortcut.">
          {own.length === 0 ? (
            <Row
              icon={Plus}
              title="Make a task"
              description="Pick what it does and when it runs, such as a clean-up on a keyboard shortcut."
              onClick={() => go({ page: 'task', taskId: null })}
            />
          ) : (
            own.map(row)
          )}
        </Group>
      )}

      {importing && (
        <ImportDialog
          view={importing}
          onClose={() => setImporting(null)}
          onAdded={(taskId) => go({ page: 'task', taskId, imported: true })}
        />
      )}
    </Page>
  );
}

type TaskRowProps = {
  task: TaskView;
  busy: boolean;
  notice: RunNotice | null;
  onOpen: () => void;
  onCheck: () => void;
  onRun: () => void;
  onStop: () => void;
  onEnabled: (on: boolean) => void;
};

function TaskRow({ task, busy, notice, onOpen, onCheck, onRun, onStop, onEnabled }: TaskRowProps) {
  const { modules } = useModules();
  const recipe = task.recipe;
  const last = task.lastRun;
  // A task that is off and not complete, such as one with no folder picked, is opened to fix first.
  const blocked = !task.enabled && !!task.problem;

  return (
    <Row
      icon={iconFor(ownerOf(recipe, modules)?.id)}
      title={task.name}
      onClick={onOpen}
      className={task.enabled ? undefined : '[&>svg:first-child]:opacity-60'}
      description={
        <span className="flex flex-col gap-0.5">
          <span className="text-soft">{recipe ? <RunsLine recipe={recipe} then={doesText(recipe)} /> : 'This task can’t be read.'}</span>
          {task.waiting ? (
            <span className="flex items-start gap-1.5 text-warn">
              <TriangleAlert className="mt-px size-3.5 shrink-0" aria-hidden /> Waiting for you. {task.waiting}
            </span>
          ) : task.problem ? (
            <span className="flex items-start gap-1.5 text-warn">
              <TriangleAlert className="mt-px size-3.5 shrink-0" aria-hidden /> {task.problem}
            </span>
          ) : notice ? (
            <span className={notice.error ? 'text-danger-text' : 'text-action-text'}>{notice.text}</span>
          ) : busy ? (
            <span className="flex items-center gap-1.5">
              <LoaderCircle className="size-3.5 animate-spin text-action-text" aria-hidden /> Running in the background…
            </span>
          ) : last ? (
            <span className="flex items-center gap-1.5">
              <RunStatusIcon run={last} className="size-3.5" />
              {when(last.startedAt)}. {sentence(last.summary)}
              {last.freedBytes > 0 && ` Freed ${size(last.freedBytes)}.`}
            </span>
          ) : (
            <span>Not run yet{task.enabled && task.nextRun ? ` · Next ${when(task.nextRun)}` : ''}</span>
          )}
        </span>
      }
    >
      {task.waiting ? (
        <Button size="sm" onClick={onCheck}>
          Check it
        </Button>
      ) : busy ? (
        <Button size="sm" onClick={onStop}>
          <Square /> Stop
        </Button>
      ) : (
        <Button size="sm" variant="quiet" disabled={!recipe || blocked} aria-label={`Run ${task.name} now`} title="Run now" onClick={onRun}>
          <Play /> Run
        </Button>
      )}
      <Switch label={`${task.name} on`} checked={task.enabled} disabled={blocked} onCheckedChange={onEnabled} />
    </Row>
  );
}
