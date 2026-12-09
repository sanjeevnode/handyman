import { enable } from '@tauri-apps/plugin-autostart';
import { Power, RefreshCw, TriangleAlert } from 'lucide-react';
import { useEffect, useState } from 'react';

import { Group, Page, PageHeader, Row } from '@/components/Layout';
import { RunsLine } from '@/components/RunsLine';
import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';
import { api, errorText } from '@/lib/api';
import { doesText } from '@/lib/describe';
import { useModules } from '@/lib/modules';
import { iconFor, ownerOf } from '@/lib/owners';
import { inApp } from '@/lib/tauri';
import type { TaskView } from '@/lib/types';

/**
 * Ready-made tasks the setup suggests: safe for everyone, or (project folders, Gradle) only
 * touching things that are made again when needed. The
 * power ones only run on their keyboard shortcut, and ask first.
 */
const SUGGESTED = [
  'clear-temp',
  'empty-recycle-bin',
  'clean-project-folders',
  'gradle-cleanup',
  'organise-downloads',
  'shut-down',
  'restart',
  'close-everything',
];

/**
 * The first-run setup: pick which ready-made tasks Handyman does, and whether it starts
 * with Windows. Shown once, before anything runs.
 */
export function Setup({ onDone }: { onDone: () => void }) {
  const { modules } = useModules();
  const [tasks, setTasks] = useState<TaskView[] | null>(null);
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const [startWithWindows, setStartWithWindows] = useState(true);
  // Off unless the user turns it on: nothing leaves the PC by itself.
  const [checkForUpdates, setCheckForUpdates] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    api.tasks().then(
      (list) => {
        const ready = list.filter((task) => task.recipe?.builtin);
        setTasks(ready);
        const suggested = (task: TaskView) => !task.problem && SUGGESTED.includes(task.recipe!.builtin!);
        setPicked(new Set(ready.filter((task) => task.enabled || suggested(task)).map((task) => task.id)));
      },
      (error) => setProblem(errorText(error)),
    );
  }, []);

  async function finish() {
    setSaving(true);
    setProblem(null);
    try {
      const unpicked = (tasks ?? []).filter((task) => !picked.has(task.id)).map((task) => task.id);
      await api.finishSetup([...picked], unpicked, checkForUpdates);
      if (inApp && startWithWindows) await enable().catch(() => undefined);
      onDone();
    } catch (error) {
      setProblem(errorText(error));
      setSaving(false);
    }
  }

  const pick = (id: number, on: boolean) =>
    setPicked((current) => {
      const next = new Set(current);
      if (on) next.add(id);
      else next.delete(id);
      return next;
    });

  return (
    <Page className="max-w-[760px] pt-10">
      <PageHeader
        title="Set up Handyman"
        description="Pick the chores Handyman does for you. They run in the background, even with this window closed, and each one ends with a short notification. You can change any of them later in Tasks."
      />

      <Group title="Ready-made tasks" description="Sorted files and anything sent to the Recycle Bin can be put back from Activity for 30 days. Temp files and build folders are deleted for good: apps and build tools make them again when needed.">
        {tasks === null && !problem && <p className="m-0 px-4 py-5 text-muted">Loading…</p>}
        {tasks?.map((task) => (
          <Row
            key={task.id}
            icon={iconFor(ownerOf(task.recipe, modules)?.id)}
            title={task.name}
            description={
              <span className="flex flex-col gap-0.5">
                {task.recipe && <RunsLine recipe={task.recipe} then={doesText(task.recipe)} />}
                {task.problem && (
                  <span className="flex items-start gap-1.5 text-warn">
                    <TriangleAlert className="mt-px size-3.5 shrink-0" aria-hidden /> {task.problem} You can do this later in Tasks.
                  </span>
                )}
              </span>
            }
          >
            <Switch
              label={task.name}
              checked={picked.has(task.id)}
              disabled={!!task.problem}
              onCheckedChange={(on) => pick(task.id, on)}
              showState
            />
          </Row>
        ))}
      </Group>

      <Group title="Startup">
        <Row icon={Power} title="Start Handyman when Windows starts" description="It starts quietly in the tray, so tasks that run at startup or on a schedule don't wait for you.">
          <Switch label="Start Handyman when Windows starts" checked={startWithWindows} onCheckedChange={setStartWithWindows} showState />
        </Row>
        <Row
          icon={RefreshCw}
          title="Check for updates every day"
          description="Asks GitHub once a day whether a new version is out, and tells you. Off unless you turn it on; Settings has a button to check any time."
        >
          <Switch label="Check for updates every day" checked={checkForUpdates} onCheckedChange={setCheckForUpdates} showState />
        </Row>
      </Group>

      {problem && <p className="m-0 text-danger-text">{problem}</p>}

      <div className="flex items-center gap-4">
        <Button variant="main" disabled={saving || tasks === null} onClick={() => void finish()}>
          {saving ? 'Starting…' : 'Start using Handyman'}
        </Button>
        <span className="text-caption text-muted">
          {picked.size === 0 ? 'Nothing is turned on yet.' : `${picked.size} ${picked.size === 1 ? 'task' : 'tasks'} will be on.`}
        </span>
      </div>
    </Page>
  );
}
