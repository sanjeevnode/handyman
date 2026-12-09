import { BatteryCharging, CalendarClock, Code, Coffee, Copy, FileOutput, FolderInput, HardDrive, Keyboard, LayoutGrid, Monitor, Play, Plus, Power, Tag, ToggleRight, Trash2, X } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';

import { Dialog } from '@/components/Dialog';
import { KeyRecorder } from '@/components/KeyRecorder';
import { Group, Page, PageHeader, Row } from '@/components/Layout';
import { Chip, StepFields, newStep, tidyStep } from '@/components/StepFields';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input, Select } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';
import { api, errorText } from '@/lib/api';
import { SHORT_DAY } from '@/lib/format';
import { useModules, type ModuleAction, type ModuleState } from '@/lib/modules';
import { useNav } from '@/lib/nav';
import { actionsByKind, iconFor } from '@/lib/owners';
import { WEEKDAYS, type Condition, type IconPlace, type IconsView, type Recipe, type Schedule, type Trigger } from '@/lib/types';
import { useRun } from '@/lib/useRun';
import { isBuilt } from '@/modules';

const blank = (): Recipe => ({ format: 1, name: '', enabled: true, when: [{ type: 'button' }], if: [], do: [] });
const DEFAULT_SCHEDULE: Schedule = { repeat: 'weekly', days: ['sun'], time: '20:00', catchUp: true };

/** The phase that builds the new-file trigger. */
const NEW_FILE_PHASE = 4;

type Primary = Exclude<Trigger, { type: 'shortcut' }>;

/** What starts a task, other than its keyboard shortcut. */
function primaryOf(recipe: Recipe): Primary {
  return (recipe.when.find((t) => t.type !== 'shortcut') as Primary | undefined) ?? { type: 'button' };
}

function keysOf(recipe: Recipe): string {
  const shortcut = recipe.when.find((t) => t.type === 'shortcut');
  return shortcut?.type === 'shortcut' ? shortcut.keys : '';
}

/**
 * Whether the task's keys run it without asking, as set in Settings. It was said yes to for
 * the saved keys, so other keys ask first again, as Handyman does when it saves them.
 */
function dontAskOf(recipe: Recipe): boolean {
  return recipe.when.some((t) => t.type === 'shortcut' && t.dontAsk === true);
}

/** Both back into one list. Running it yourself always works, so "button" goes when there is a shortcut. */
function joinWhen(primary: Primary, keys: string, dontAsk = false): Trigger[] {
  const shortcut: Trigger[] = keys.trim() ? [{ type: 'shortcut', keys: keys.trim(), ...(dontAsk ? { dontAsk } : {}) }] : [];
  if (primary.type === 'button' && shortcut.length) return shortcut;
  return [primary, ...shortcut];
}

function newPrimary(type: Primary['type']): Primary {
  if (type === 'schedule') return { type: 'schedule', ...DEFAULT_SCHEDULE };
  if (type === 'newFile') return { type: 'newFile', folder: '' };
  return { type } as Primary;
}

/** A task's settings, as in Windows Settings: when it runs, what it does and what must be true. */
export function TaskDetails({ taskId, copied = false, imported = false }: { taskId: number | null; copied?: boolean; imported?: boolean }) {
  const { go } = useNav();
  const { modules } = useModules();
  const [draft, setDraft] = useState<Recipe | null>(taskId === null ? blank() : null);
  const [problem, setProblem] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [picking, setPicking] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [copying, setCopying] = useState(false);
  const [exported, setExported] = useState<string | null>(null);
  // The keys as saved, and whether they ask first.
  const [savedKeys, setSavedKeys] = useState({ keys: '', dontAsk: false });
  const { run, starting, notice } = useRun();

  useEffect(() => {
    if (taskId === null) return;
    api.task(taskId).then(
      (task) => {
        const recipe = task.recipe ?? blank();
        setDraft(recipe);
        setSavedKeys({ keys: keysOf(recipe), dontAsk: dontAskOf(recipe) });
      },
      (error) => setProblem(errorText(error)),
    );
  }, [taskId]);

  const actions = useMemo(() => actionsByKind(modules), [modules]);

  if (!draft) {
    return (
      <Page>
        <p className="m-0 text-muted">{problem ?? 'Opening the task…'}</p>
      </Page>
    );
  }

  const update = (change: Partial<Recipe>) => setDraft({ ...draft, ...change });
  const builtin = !!draft.builtin;
  const primary = primaryOf(draft);
  const keys = keysOf(draft);
  const dontAsk = dontAskOf(draft);
  const hasProjects = draft.do.some((step) => step.type === 'cleanProjectFolders');
  const finds = draft.do.some((step) => actions.get(step.type)?.guard === 'preview');
  const back = () => go({ page: 'tasks' });

  async function save() {
    if (!draft) return;
    setSaving(true);
    setProblem(null);
    try {
      await api.save(taskId, {
        ...draft,
        name: draft.name.trim(),
        if: projectConditions(draft.if, hasProjects),
        do: draft.do.map(tidyStep),
      });
      back();
    } catch (error) {
      setProblem(errorText(error));
      setSaving(false);
    }
  }

  async function duplicate() {
    if (taskId === null) return;
    setCopying(true);
    setProblem(null);
    try {
      const copy = await api.duplicate(taskId);
      go({ page: 'task', taskId: copy.id, copied: true });
    } catch (error) {
      setProblem(errorText(error));
      setCopying(false);
    }
  }

  async function exportTask() {
    if (taskId === null) return;
    setProblem(null);
    try {
      const path = await api.files.exportTask(taskId);
      if (path) setExported(path);
    } catch (error) {
      setProblem(errorText(error));
    }
  }

  async function remove() {
    if (taskId === null) return;
    try {
      await api.remove(taskId);
      back();
    } catch (error) {
      setDeleting(false);
      setProblem(errorText(error));
    }
  }

  return (
    <Page className="pb-0">
      <PageHeader
        back={{ label: 'Tasks', onClick: back }}
        title={taskId === null ? 'New task' : draft.name || 'Task'}
        description={builtin ? 'A ready-made task. You can change when it runs and its settings.' : undefined}
        actions={
          taskId !== null && (
            <>
              {finds && <Button onClick={() => go({ page: 'check', taskId })}>See what it finds</Button>}
              <Button disabled={starting.has(taskId)} onClick={() => void run({ id: taskId, name: draft.name })}>
                <Play /> {starting.has(taskId) ? 'Running…' : 'Run now'}
              </Button>
            </>
          )
        }
      />

      {notice && <p className={notice.error ? 'm-0 text-danger-text' : 'm-0 text-action-text'}>{notice.text}</p>}
      {copied && !notice && (
        <p role="status" className="m-0 text-soft">
          This is a copy. It's off and has no shortcut, so it doesn't run beside the original. Change what you need, then turn it on.
        </p>
      )}
      {imported && !notice && (
        <p role="status" className="m-0 text-soft">
          Added from a file, switched off. Check each step, then turn it on and save.
        </p>
      )}
      {exported && (
        <p role="status" className="m-0 text-soft">
          Saved as <span data-selectable className="font-mono text-code break-all">{exported}</span>. Anyone with Handyman can import it from Tasks; it arrives off.
        </p>
      )}

      <Group title="General">
        <Row icon={Tag} title="Name">
          <Input
            aria-label="Task name"
            className="w-[300px]"
            placeholder="Quick clean-up"
            value={draft.name}
            onChange={(event) => update({ name: event.target.value })}
          />
        </Row>
        <Row icon={ToggleRight} title="Turned on" description="When it's off, it runs only when you run it yourself.">
          <Switch label="Task turned on" checked={draft.enabled} onCheckedChange={(enabled) => update({ enabled })} showState />
        </Row>
      </Group>

      <Group title="When it runs" description="It runs in the background, even with this window closed, and ends with a notification.">
        <Row
          icon={primary.type === 'schedule' ? CalendarClock : primary.type === 'startup' ? Power : primary.type === 'newFile' ? FolderInput : Play}
          title="Runs"
          below={
            primary.type === 'schedule' ? (
              <ScheduleForm schedule={primary} onChange={(schedule) => update({ when: joinWhen({ type: 'schedule', ...schedule }, keys, dontAsk) })} />
            ) : primary.type === 'newFile' ? (
              <div className="flex flex-col gap-1.5">
                <label className="flex items-center gap-2">
                  <span className="text-soft">Folder</span>
                  <Input
                    className="w-full max-w-[420px] font-mono text-code"
                    placeholder="C:\Users\you\Downloads"
                    value={primary.folder}
                    onChange={(event) => update({ when: joinWhen({ type: 'newFile', folder: event.target.value }, keys, dontAsk) })}
                  />
                </label>
                <span className="text-caption text-muted">
                  It runs about two minutes after new files arrive, once they are finished.
                </span>
              </div>
            ) : undefined
          }
        >
          <Select
            aria-label="When it runs"
            className="w-[260px]"
            value={primary.type}
            onChange={(event) => update({ when: joinWhen(newPrimary(event.target.value as Primary['type']), keys, dontAsk) })}
          >
            <option value="button">Only when I run it</option>
            <option value="startup">When the PC starts</option>
            <option value="schedule">On a schedule</option>
            {isBuilt(NEW_FILE_PHASE) && <option value="newFile">When a new file arrives</option>}
          </Select>
        </Row>
        <Row
          icon={Keyboard}
          title="Keyboard shortcut"
          description="Runs it from anywhere, without opening Handyman."
          below={
            <KeyRecorder
              keys={keys}
              onChange={(next) => {
                const same = next.trim().toLowerCase() === savedKeys.keys.toLowerCase();
                update({ when: joinWhen(primary, next, same && savedKeys.dontAsk) });
              }}
            />
          }
        />
      </Group>

      {taskId !== null && <TaskIcons taskId={taskId} />}

      <Group
        title="What it does"
        description={builtin ? 'The steps of a ready-made task stay as they are. Their settings are yours.' : 'The steps run in order.'}
      >
        {draft.do.map((step, index) => {
          const action = actions.get(step.type);
          return (
            <Row
              key={index}
              icon={iconFor(action?.module.id)}
              title={action?.name ?? step.type}
              description={
                !action
                  ? 'No module offers this step.'
                  : !action.module.on
                    ? `${action.module.name} is turned off in Settings, so this task won't run.`
                    : action.module.name
              }
              below={<StepFields step={step} onChange={(next) => update({ do: draft.do.map((s, i) => (i === index ? next : s)) })} />}
            >
              {!builtin && (
                <Button size="sm" variant="quiet" aria-label={`Remove ${action?.name ?? step.type}`} onClick={() => update({ do: draft.do.filter((_, i) => i !== index) })}>
                  <X /> Remove
                </Button>
              )}
            </Row>
          );
        })}
        {!builtin && (
          <Row
            icon={Plus}
            title={draft.do.length === 0 ? 'Add the first step' : 'Add a step'}
            description={draft.do.length === 0 ? 'Such as clearing the Temp folder or emptying the Recycle Bin.' : undefined}
            onClick={() => setPicking(true)}
          />
        )}
      </Group>

      <Group title="Only run if" description="Optional. Checked when it runs on its own. Running it yourself skips these.">
        <Conditions conditions={draft.if} showProjects={hasProjects} onChange={(conditions) => update({ if: conditions })} />
      </Group>

      {problem && <p className="m-0 text-danger-text">{problem}</p>}

      <footer className="sticky bottom-0 z-10 -mx-8 flex items-center gap-2 border-t border-line bg-page px-8 py-4">
        <Button variant="main" disabled={saving} onClick={() => void save()}>
          {saving ? 'Saving…' : taskId === null ? 'Make task' : 'Save'}
        </Button>
        <Button onClick={back}>Cancel</Button>
        <span className="flex-1" />
        {taskId !== null && (
          <>
            <Button variant="quiet" disabled={copying} title="Copies the task as it was last saved" onClick={() => void duplicate()}>
              <Copy /> Duplicate
            </Button>
            <Button variant="quiet" title="Saves the task, as it was last saved, as a file to share" onClick={() => void exportTask()}>
              <FileOutput /> Export
            </Button>
            <Button variant="quiet" className="text-danger-text hover:bg-danger-tint hover:text-danger-text" onClick={() => setDeleting(true)}>
              <Trash2 /> Delete task
            </Button>
          </>
        )}
      </footer>

      {picking && (
        <ActionPicker
          modules={modules}
          onClose={() => setPicking(false)}
          onPick={(action) => {
            setPicking(false);
            update({ do: [...draft.do, newStep(action.kind)], name: draft.name || (draft.do.length === 0 ? action.name : draft.name) });
          }}
        />
      )}

      {deleting && (
        <Dialog
          title={`Delete "${draft.name}"?`}
          onClose={() => setDeleting(false)}
          actions={
            <>
              <Button onClick={() => setDeleting(false)}>Keep it</Button>
              <Button variant="danger" onClick={() => void remove()}>
                Delete task
              </Button>
            </>
          }
        >
          {builtin
            ? "The task goes and isn't made again. What it did stays in Activity. To stop it for now, turn it off instead."
            : 'The task goes, but what it did stays in Activity.'}
        </Dialog>
      )}
    </Page>
  );
}

/** The task's icons on the desktop and in the Start menu. Each switch acts at once, not on Save. */
function TaskIcons({ taskId }: { taskId: number }) {
  const [icons, setIcons] = useState<IconsView | null>(null);
  const [busy, setBusy] = useState<IconPlace | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    api.icons.get(taskId).then(setIcons, (error) => setProblem(errorText(error)));
  }, [taskId]);

  const set = (place: IconPlace, on: boolean) => {
    setBusy(place);
    setProblem(null);
    api.icons
      .set(taskId, place, on)
      .then(setIcons, (error) => setProblem(errorText(error)))
      .finally(() => setBusy(null));
  };

  return (
    <Group title="Shortcut icons" description="A click runs the task in the background, like its keyboard shortcut. These change at once.">
      <Row icon={Monitor} title="On the desktop" description="Double-click it to run the task.">
        <Switch
          label="Icon on the desktop"
          checked={icons?.desktop ?? false}
          disabled={!icons || busy !== null}
          onCheckedChange={(on) => set('desktop', on)}
          showState
        />
      </Row>
      <Row icon={LayoutGrid} title="In the Start menu" description="In the Handyman tasks folder. Right-click it there to pin it to Start or the taskbar.">
        <Switch
          label="Icon in the Start menu"
          checked={icons?.startMenu ?? false}
          disabled={!icons || busy !== null}
          onCheckedChange={(on) => set('startMenu', on)}
          showState
        />
      </Row>
      {problem && <p className="m-0 px-4 py-3 text-caption text-danger-text">{problem}</p>}
    </Group>
  );
}

function ScheduleForm({ schedule, onChange }: { schedule: Schedule; onChange: (schedule: Schedule) => void }) {
  const set = (change: Partial<Schedule>) => onChange({ ...schedule, ...change });
  const toggleDay = (day: (typeof WEEKDAYS)[number]) => {
    const days = schedule.days.includes(day) ? schedule.days.filter((d) => d !== day) : [...schedule.days, day];
    set({ days: WEEKDAYS.filter((d) => days.includes(d)) });
  };

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center gap-2">
        <Select
          aria-label="How often"
          className="w-[160px]"
          value={schedule.repeat}
          onChange={(event) => {
            const repeat = event.target.value as Schedule['repeat'];
            set({ repeat, days: repeat === 'daily' ? [] : repeat === 'monthly' ? schedule.days.slice(0, 1) : schedule.days.length ? schedule.days : ['sun'] });
          }}
        >
          <option value="daily">Every day</option>
          <option value="weekly">Every week</option>
          <option value="monthly">Every month</option>
        </Select>
        <span className="text-soft">at</span>
        <Input type="time" aria-label="Time" className="w-[120px]" value={schedule.time} onChange={(e) => set({ time: e.target.value })} />
      </div>
      {schedule.repeat !== 'daily' && (
        <div className="flex flex-col gap-1.5">
          <span className="text-caption text-muted">
            {schedule.repeat === 'weekly' ? 'On' : 'On the first of these in the month. None picked: on the 1st.'}
          </span>
          <div className="flex flex-wrap gap-1.5">
            {WEEKDAYS.map((day) => (
              <Chip
                key={day}
                on={schedule.days.includes(day)}
                onClick={() => (schedule.repeat === 'monthly' ? set({ days: schedule.days[0] === day ? [] : [day] }) : toggleDay(day))}
              >
                {SHORT_DAY[day]}
              </Chip>
            ))}
          </div>
        </div>
      )}
      <Checkbox checked={schedule.catchUp} onCheckedChange={(catchUp) => set({ catchUp })}>
        If the PC was off then, run it when the PC next starts
      </Checkbox>
    </div>
  );
}

/** How long a project must be left before its build folders go, unless the task says. */
const PROJECT_DAYS = 14;

/**
 * The conditions to save. A task that cleans project folders always has the project
 * condition (the module applies 14 days without it, so it is written down); other tasks don't.
 */
function projectConditions(conditions: Condition[], hasProjects: boolean): Condition[] {
  const others = conditions.filter((c) => c.type !== 'projectNotChangedFor');
  if (!hasProjects) return others;
  return [...others, find(conditions, 'projectNotChangedFor') ?? { type: 'projectNotChangedFor', days: PROJECT_DAYS }];
}

const find = <T extends Condition['type']>(conditions: Condition[], type: T) =>
  conditions.find((c) => c.type === type) as Extract<Condition, { type: T }> | undefined;

function Conditions({ conditions, showProjects, onChange }: { conditions: Condition[]; showProjects: boolean; onChange: (conditions: Condition[]) => void }) {
  const toggle = (type: Condition['type'], on: boolean, make: () => Condition) =>
    onChange(on ? [...conditions.filter((c) => c.type !== type), make()] : conditions.filter((c) => c.type !== type));
  const replace = (next: Condition) => onChange(conditions.map((c) => (c.type === next.type ? next : c)));
  const number = (text: string) => Math.max(1, Math.floor(Number(text) || 1));
  const idle = find(conditions, 'idleFor');
  const space = find(conditions, 'freeSpaceBelow');
  const projects = find(conditions, 'projectNotChangedFor');

  return (
    <>
      <Row icon={BatteryCharging} title="The PC is plugged in" description="Laptops only run it on mains power.">
        <Switch
          label="Only when plugged in"
          checked={!!find(conditions, 'pluggedIn')}
          onCheckedChange={(on) => toggle('pluggedIn', on, () => ({ type: 'pluggedIn' }))}
        />
      </Row>
      <Row
        icon={Coffee}
        title="I'm not using the PC"
        description="Waits until the mouse and keyboard have been still for a while."
        below={
          idle && (
            <label className="flex items-center gap-2">
              <span className="text-soft">For</span>
              <Input
                type="number"
                aria-label="Idle minutes"
                className="w-[84px]"
                value={idle.minutes}
                onChange={(e) => replace({ type: 'idleFor', minutes: number(e.target.value) })}
              />
              <span className="text-soft">minutes</span>
            </label>
          )
        }
      >
        <Switch label="Only when idle" checked={!!idle} onCheckedChange={(on) => toggle('idleFor', on, () => ({ type: 'idleFor', minutes: 10 }))} />
      </Row>
      <Row
        icon={HardDrive}
        title="A drive is low on space"
        description="Skips the run while there's room to spare."
        below={
          space && (
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-soft">Drive</span>
              <Input aria-label="Drive" className="w-[64px]" value={space.drive} onChange={(e) => replace({ ...space, drive: e.target.value })} />
              <span className="text-soft">has less than</span>
              <Input type="number" aria-label="Gigabytes free" className="w-[84px]" value={space.gb} onChange={(e) => replace({ ...space, gb: number(e.target.value) })} />
              <span className="text-soft">GB free</span>
            </div>
          )
        }
      >
        <Switch
          label="Only when a drive is low on space"
          checked={!!space}
          onCheckedChange={(on) => toggle('freeSpaceBelow', on, () => ({ type: 'freeSpaceBelow', drive: 'C:', gb: 20 }))}
        />
      </Row>
      {showProjects && (
        <Row
          icon={Code}
          title="Projects I haven't changed for"
          description="Projects changed more recently keep their build folders, even when you run it yourself."
        >
          <label className="flex items-center gap-2">
            <Input
              type="number"
              aria-label="Days unchanged"
              className="w-[84px]"
              value={projects?.days ?? PROJECT_DAYS}
              onChange={(e) =>
                onChange([...conditions.filter((c) => c.type !== 'projectNotChangedFor'), { type: 'projectNotChangedFor', days: number(e.target.value) }])
              }
            />
            <span className="text-soft">days</span>
          </label>
        </Row>
      )}
    </>
  );
}

/** Every step the built modules offer, by module. */
function ActionPicker({ modules, onPick, onClose }: { modules: ModuleState[]; onPick: (action: ModuleAction) => void; onClose: () => void }) {
  const offering = modules.filter((m) => m.actions.length > 0 && isBuilt(m.phase));
  return (
    <Dialog title="Add a step" onClose={onClose} actions={<Button onClick={onClose}>Cancel</Button>}>
      <div className="-mx-2 flex max-h-[420px] flex-col gap-4 overflow-y-auto">
        {offering.map((module) => {
          const Icon = iconFor(module.id);
          return (
            <div key={module.id} className="flex flex-col gap-0.5">
              <span className="px-2 pb-1 text-caption font-semibold text-muted">
                {module.name}
                {!module.on && ' · turned off in Settings'}
              </span>
              {module.actions.map((action) => {
                const later = action.release !== 'v1';
                return (
                  <button
                    key={action.kind}
                    type="button"
                    disabled={later || !module.on}
                    onClick={() => onPick(action)}
                    className="flex h-9 items-center gap-3 rounded-[var(--radius-control)] px-2 text-left text-ink transition-colors hover:bg-hover disabled:text-muted disabled:hover:bg-transparent"
                  >
                    <Icon className="size-4 shrink-0 text-soft" strokeWidth={1.5} aria-hidden />
                    <span className="flex-1">{action.name}</span>
                    {later && <span className="text-caption text-muted">Later</span>}
                  </button>
                );
              })}
            </div>
          );
        })}
      </div>
    </Dialog>
  );
}
