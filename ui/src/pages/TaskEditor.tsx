import { Plus, Trash2, X } from 'lucide-react';
import { useEffect, useMemo, useState, type ReactNode } from 'react';

import { Dialog } from '@/components/Dialog';
import { KeyRecorder } from '@/components/KeyRecorder';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Input, Textarea } from '@/components/ui/input';
import { api, errorText } from '@/lib/api';
import { SHORT_DAY, whenText } from '@/lib/format';
import { useModules, type ModuleAction, type ModuleState } from '@/lib/modules';
import { useNav } from '@/lib/nav';
import { actionsByKind } from '@/lib/owners';
import { WEEKDAYS, type Condition, type Recipe, type Schedule, type Step, type Trigger } from '@/lib/types';
import { cn } from '@/lib/utils';
import { actionUi, notBuiltYet, type Field } from '@/modules';

const blank = (): Recipe => ({ format: 1, name: '', enabled: true, when: [{ type: 'button' }], if: [], do: [] });
const DEFAULT_SCHEDULE: Schedule = { repeat: 'weekly', days: ['sun'], time: '21:00', catchUp: true };

type WhenChoice = { type: Trigger['type']; label: string; phase?: number };
const WHENS: WhenChoice[] = [
  { type: 'button', label: 'When I click it' },
  { type: 'startup', label: 'When the PC starts' },
  { type: 'schedule', label: 'On a schedule' },
  { type: 'newFile', label: 'When a new file arrives in a folder', phase: 4 },
  { type: 'shortcut', label: 'With a keyboard shortcut' },
];

export function TaskEditor({ taskId }: { taskId: number | null }) {
  const { go } = useNav();
  const { modules } = useModules();
  const [draft, setDraft] = useState<Recipe | null>(taskId === null ? blank() : null);
  const [problem, setProblem] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [picking, setPicking] = useState(false);
  const [deleting, setDeleting] = useState(false);

  useEffect(() => {
    if (taskId === null) return;
    api.task(taskId).then(
      (task) => setDraft(task.recipe ?? blank()),
      (error) => setProblem(errorText(error)),
    );
  }, [taskId]);

  const actions = useMemo(() => actionsByKind(modules), [modules]);

  if (!draft) {
    return <p className="text-muted">{problem ?? 'Opening the task…'}</p>;
  }

  const update = (change: Partial<Recipe>) => setDraft({ ...draft, ...change });
  const trigger = draft.when[0] ?? { type: 'button' };
  const hasProjects = draft.do.some((step) => step.type === 'cleanProjectFolders');

  async function save() {
    if (!draft) return;
    setSaving(true);
    setProblem(null);
    try {
      await api.save(taskId, tidy(draft, hasProjects));
      go({ page: 'tasks' });
    } catch (error) {
      setProblem(errorText(error));
    } finally {
      setSaving(false);
    }
  }

  async function remove() {
    if (taskId === null) return;
    try {
      await api.remove(taskId);
      go({ page: 'tasks' });
    } catch (error) {
      setDeleting(false);
      setProblem(errorText(error));
    }
  }

  const phrases = draft.do.map((step) => actionUi(step.type)?.phrase(step) ?? actions.get(step.type)?.name.toLowerCase() ?? step.type);
  const guards = draft.do.map((step) => actions.get(step.type)?.guard);
  const sentence = phrases.length
    ? `${whenText(draft.when, tidyConditions(draft.if, hasProjects))}, Handyman will ${phrases.join(', then ')}.`
    : 'Add a step to say what the task does.';

  return (
    <div className="flex max-w-[860px] flex-col gap-5">
      <header className="flex flex-col gap-1">
        <button className="self-start text-caption text-muted hover:text-ink" onClick={() => go({ page: 'tasks' })}>
          Tasks /
        </button>
        <h1 className="m-0 font-display text-title">{taskId === null ? 'New task' : 'Edit task'}</h1>
      </header>

      <Section title="Name">
        <Input
          aria-label="Task name"
          className="w-full max-w-[420px]"
          placeholder="Clean project build folders"
          value={draft.name}
          onChange={(event) => update({ name: event.target.value })}
        />
      </Section>

      <Section title="When" caption="What starts it. You can always run it from the Tasks screen too.">
        <div role="radiogroup" aria-label="When" className="flex flex-col gap-2">
          {WHENS.map((choice) => {
            const chosen = trigger.type === choice.type;
            return (
              <div key={choice.type} className="flex flex-col gap-2">
                <button
                  role="radio"
                  aria-checked={chosen}
                  disabled={choice.phase !== undefined}
                  onClick={() => update({ when: [newTrigger(choice.type)] })}
                  className="flex items-center gap-2.5 text-left disabled:opacity-50"
                >
                  <span
                    className={cn(
                      'round grid size-[18px] place-items-center rounded-full',
                      chosen ? 'border-2 border-action-text' : 'border border-off',
                    )}
                  >
                    {chosen && <span className="round size-2 rounded-full bg-action-text" />}
                  </span>
                  {choice.label}
                  {choice.phase !== undefined && <span className="text-caption text-muted">Comes in phase {choice.phase}</span>}
                </button>
                {chosen && trigger.type === 'shortcut' && (
                  <KeyRecorder keys={trigger.keys} onChange={(keys) => update({ when: [{ type: 'shortcut', keys }] })} />
                )}
                {chosen && trigger.type === 'schedule' && (
                  <ScheduleForm schedule={trigger} onChange={(schedule) => update({ when: [{ type: 'schedule', ...schedule }] })} />
                )}
              </div>
            );
          })}
        </div>
      </Section>

      <Section
        title="If"
        caption="Optional. Tick any that must be true before it starts on its own. Running it yourself skips them."
      >
        <ConditionsForm conditions={draft.if} showProjects={hasProjects} onChange={(conditions) => update({ if: conditions })} />
      </Section>

      <Section title="Do" caption="The steps, in order.">
        <div className="flex flex-col gap-3">
          {draft.do.map((step, index) => (
            <StepCard
              key={index}
              step={step}
              action={actions.get(step.type)}
              onChange={(next) => update({ do: draft.do.map((s, i) => (i === index ? next : s)) })}
              onRemove={() => update({ do: draft.do.filter((_, i) => i !== index) })}
            />
          ))}
          <Button className="self-start" onClick={() => setPicking(true)}>
            <Plus /> Add a step
          </Button>
        </div>
      </Section>

      <Card className="flex flex-col gap-1 border-action-text/40 bg-action-tint p-4">
        <span className="text-caption font-semibold text-action-text">In plain words</span>
        <p className="m-0">{sentence}</p>
        {guards.includes('preview') && (
          <span className="text-caption text-soft">The first time, you see what it found before anything is deleted or moved.</span>
        )}
        {guards.includes('confirm') && <span className="text-caption text-soft">It asks you before it ends your work.</span>}
      </Card>

      {problem && <p className="m-0 text-danger-text">{problem}</p>}

      <footer className="flex items-center gap-2">
        <Button variant="main" disabled={saving} onClick={() => void save()}>
          {saving ? 'Saving…' : 'Save task'}
        </Button>
        <Button onClick={() => go({ page: 'tasks' })}>Cancel</Button>
        <span className="flex-1" />
        {taskId !== null && (
          <Button variant="quiet" className="text-danger-text hover:bg-danger-tint" onClick={() => setDeleting(true)}>
            <Trash2 /> Delete task
          </Button>
        )}
      </footer>

      {picking && (
        <ActionPicker
          modules={modules}
          onClose={() => setPicking(false)}
          onPick={(action) => {
            setPicking(false);
            update({ do: [...draft.do, newStep(action.kind)] });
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
          The task goes, but what it did stays in Activity.
        </Dialog>
      )}
    </div>
  );
}

function Section({ title, caption, children }: { title: string; caption?: string; children: ReactNode }) {
  return (
    <Card className="flex flex-col gap-3 p-4">
      <div className="flex flex-col gap-0.5">
        <h2 className="m-0 text-subtitle">{title}</h2>
        {caption && <span className="text-caption text-muted">{caption}</span>}
      </div>
      {children}
    </Card>
  );
}

function newTrigger(type: Trigger['type']): Trigger {
  switch (type) {
    case 'schedule':
      return { type: 'schedule', ...DEFAULT_SCHEDULE };
    case 'newFile':
      return { type: 'newFile', folder: '' };
    case 'shortcut':
      return { type: 'shortcut', keys: '' };
    default:
      return { type };
  }
}

function ScheduleForm({ schedule, onChange }: { schedule: Schedule; onChange: (schedule: Schedule) => void }) {
  const set = (change: Partial<Schedule>) => onChange({ ...schedule, ...change });
  const toggleDay = (day: (typeof WEEKDAYS)[number]) => {
    const days = schedule.days.includes(day) ? schedule.days.filter((d) => d !== day) : [...schedule.days, day];
    set({ days: WEEKDAYS.filter((d) => days.includes(d)) });
  };

  return (
    <div className="ml-7 flex flex-col gap-3 border-l border-line pl-4">
      <div className="flex flex-wrap items-center gap-2">
        {(['daily', 'weekly', 'monthly'] as const).map((repeat) => (
          <Chip key={repeat} on={schedule.repeat === repeat} onClick={() => set({ repeat, days: repeat === 'daily' ? [] : schedule.days })}>
            {repeat === 'daily' ? 'Every day' : repeat === 'weekly' ? 'Every week' : 'Every month'}
          </Chip>
        ))}
      </div>
      {schedule.repeat !== 'daily' && (
        <div className="flex flex-col gap-1.5">
          <span className="text-caption text-muted">
            {schedule.repeat === 'weekly' ? 'On' : 'On the first of the month that is a (none picked: the 1st)'}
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
      <label className="flex items-center gap-2">
        <span className="text-caption text-muted">At</span>
        <Input type="time" aria-label="Time" className="w-[136px]" value={schedule.time} onChange={(e) => set({ time: e.target.value })} />
      </label>
      <Checkbox checked={schedule.catchUp} onCheckedChange={(catchUp) => set({ catchUp })}>
        If the PC was off at that time, run it when the PC next starts
      </Checkbox>
    </div>
  );
}

function Chip({ on, onClick, children }: { on: boolean; onClick: () => void; children: ReactNode }) {
  return (
    <button
      aria-pressed={on}
      onClick={onClick}
      className={cn(
        'h-7 px-2.5 text-[13px] cut-sm',
        on ? 'border border-action-text/45 bg-action-tint text-action-text' : 'border border-[rgb(245_245_247/0.30)] text-muted hover:text-ink',
      )}
    >
      {children}
    </button>
  );
}

const find = <T extends Condition['type']>(conditions: Condition[], type: T) =>
  conditions.find((c) => c.type === type) as Extract<Condition, { type: T }> | undefined;

function ConditionsForm({
  conditions,
  showProjects,
  onChange,
}: {
  conditions: Condition[];
  showProjects: boolean;
  onChange: (conditions: Condition[]) => void;
}) {
  const toggle = (type: Condition['type'], on: boolean, make: () => Condition) =>
    onChange(on ? [...conditions.filter((c) => c.type !== type), make()] : conditions.filter((c) => c.type !== type));
  const replace = (next: Condition) => onChange(conditions.map((c) => (c.type === next.type ? next : c)));
  const idle = find(conditions, 'idleFor');
  const space = find(conditions, 'freeSpaceBelow');
  const projects = find(conditions, 'projectNotChangedFor');
  const number = (text: string) => Math.max(1, Math.floor(Number(text) || 1));

  return (
    <div className="flex flex-col gap-2.5">
      <Checkbox checked={!!find(conditions, 'pluggedIn')} onCheckedChange={(on) => toggle('pluggedIn', on, () => ({ type: 'pluggedIn' }))}>
        The PC is plugged in
      </Checkbox>
      {/* A condition's boxes show only once it is ticked, so the ones that are off don't look like settings to fill in. */}
      <div className="flex min-h-8 flex-wrap items-center gap-2">
        <Checkbox checked={!!idle} onCheckedChange={(on) => toggle('idleFor', on, () => ({ type: 'idleFor', minutes: 10 }))}>
          {idle ? "I haven't used the PC for" : "I haven't used the PC for a while"}
        </Checkbox>
        {idle && (
          <>
            <Input
              type="number"
              aria-label="Idle minutes"
              className="w-[72px]"
              value={idle.minutes}
              onChange={(e) => replace({ type: 'idleFor', minutes: number(e.target.value) })}
            />
            <span>minutes</span>
          </>
        )}
      </div>
      <div className="flex min-h-8 flex-wrap items-center gap-2">
        <Checkbox
          checked={!!space}
          onCheckedChange={(on) => toggle('freeSpaceBelow', on, () => ({ type: 'freeSpaceBelow', drive: 'C:', gb: 20 }))}
        >
          {space ? 'Drive' : 'A drive is low on space'}
        </Checkbox>
        {space && (
          <>
            <Input aria-label="Drive" className="w-[56px]" value={space.drive} onChange={(e) => replace({ ...space, drive: e.target.value })} />
            <span>has less than</span>
            <Input
              type="number"
              aria-label="Gigabytes free"
              className="w-[72px]"
              value={space.gb}
              onChange={(e) => replace({ ...space, gb: number(e.target.value) })}
            />
            <span>GB free</span>
          </>
        )}
      </div>
      {showProjects && (
        <div className="flex min-h-8 flex-wrap items-center gap-2">
          <Checkbox
            checked={!!projects}
            onCheckedChange={(on) => toggle('projectNotChangedFor', on, () => ({ type: 'projectNotChangedFor', days: 14 }))}
          >
            {projects ? "Only projects I haven't changed for" : "Only projects I haven't changed for a while"}
          </Checkbox>
          {projects && (
            <>
              <Input
                type="number"
                aria-label="Days unchanged"
                className="w-[72px]"
                value={projects.days}
                onChange={(e) => replace({ type: 'projectNotChangedFor', days: number(e.target.value) })}
              />
              <span>days</span>
            </>
          )}
        </div>
      )}
    </div>
  );
}

/** Drops "project not changed" when no step cleans projects: it only means something to those. */
function tidyConditions(conditions: Condition[], hasProjects: boolean) {
  return hasProjects ? conditions : conditions.filter((c) => c.type !== 'projectNotChangedFor');
}

/** Ready to save: list settings without blank lines, and empty optional settings left out. */
function tidy(recipe: Recipe, hasProjects: boolean): Recipe {
  return {
    ...recipe,
    name: recipe.name.trim(),
    if: tidyConditions(recipe.if, hasProjects),
    do: recipe.do.map((step) => {
      const clean: Step = { type: step.type };
      for (const [key, value] of Object.entries(step)) {
        if (key === 'type' || value === undefined || value === '') continue;
        clean[key] = Array.isArray(value) ? value.map((v) => (typeof v === 'string' ? v.trim() : v)).filter((v) => v !== '') : value;
      }
      return clean;
    }),
  };
}

function newStep(kind: string): Step {
  const step: Step = { type: kind };
  for (const field of actionUi(kind)?.fields ?? []) {
    if ('optional' in field && field.optional) continue;
    if (field.type === 'lines' || field.type === 'choices') step[field.key] = [];
    else if (field.type === 'text') step[field.key] = '';
    else if ('default' in field && field.default !== undefined) step[field.key] = field.default;
  }
  return step;
}

type Action = ModuleAction & { module: ModuleState };

function StepCard({ step, action, onChange, onRemove }: { step: Step; action?: Action; onChange: (step: Step) => void; onRemove: () => void }) {
  const ui = actionUi(step.type);
  return (
    <div className="flex flex-col gap-3 border border-line-card bg-page p-3.5 cut-md">
      <div className="flex items-start gap-3">
        <div className="flex flex-1 flex-col">
          <span className="font-semibold">{action?.name ?? step.type}</span>
          <span className="text-caption text-muted">
            {action ? action.module.name : 'No module offers this action'}
            {action && !action.module.on && ' · turned off in Settings, so this task won’t run'}
            {action && notBuiltYet(action.module.phase)}
          </span>
        </div>
        <Button size="sm" variant="quiet" aria-label={`Remove ${action?.name ?? step.type}`} onClick={onRemove}>
          <X /> Remove
        </Button>
      </div>
      {ui?.fields.map((field) => (
        <FieldInput key={field.key} field={field} value={step[field.key]} onChange={(value) => onChange({ ...step, [field.key]: value })} />
      ))}
    </div>
  );
}

function FieldInput({ field, value, onChange }: { field: Field; value: unknown; onChange: (value: unknown) => void }) {
  switch (field.type) {
    case 'days':
    case 'number': {
      const on = typeof value === 'number';
      const fallback = field.default ?? 1;
      const suffix = field.type === 'days' ? 'days' : field.suffix;
      const input = (
        <Input
          type="number"
          aria-label={field.label}
          className="w-[84px]"
          min={field.type === 'number' ? field.min : 1}
          max={field.type === 'number' ? field.max : 36500}
          disabled={!on && !!field.optional}
          value={on ? (value as number) : fallback}
          onChange={(e) => onChange(Math.max(1, Math.floor(Number(e.target.value) || 1)))}
        />
      );
      return (
        <div className="flex flex-wrap items-center gap-2">
          {field.optional ? (
            <Checkbox checked={on} onCheckedChange={(checked) => onChange(checked ? fallback : undefined)}>
              {field.label}
            </Checkbox>
          ) : (
            <span>{field.label}</span>
          )}
          {input}
          {suffix && <span>{suffix}</span>}
        </div>
      );
    }
    case 'text':
      return (
        <label className="flex flex-col gap-1">
          <span className="text-caption text-muted">
            {field.label}
            {field.optional && ' (optional)'}
          </span>
          <Input
            className={cn('w-full', field.mono && 'font-mono text-code')}
            placeholder={field.placeholder}
            value={typeof value === 'string' ? value : ''}
            onChange={(e) => onChange(e.target.value)}
          />
        </label>
      );
    case 'lines':
      return (
        <label className="flex flex-col gap-1">
          <span className="text-caption text-muted">{field.label}</span>
          <Textarea
            className="w-full font-mono text-code"
            placeholder={field.placeholder}
            value={Array.isArray(value) ? value.join('\n') : ''}
            onChange={(e) => onChange(e.target.value.split('\n'))}
          />
        </label>
      );
    case 'choices': {
      const picked = Array.isArray(value) ? (value as string[]) : [];
      return (
        <div className="flex flex-col gap-1.5">
          <span className="text-caption text-muted">{field.label}</span>
          <div className="flex flex-wrap gap-1.5">
            {field.options.map((option) => (
              <Chip
                key={option.value}
                on={picked.includes(option.value)}
                onClick={() =>
                  onChange(picked.includes(option.value) ? picked.filter((v) => v !== option.value) : [...picked, option.value])
                }
              >
                {option.label}
              </Chip>
            ))}
          </div>
        </div>
      );
    }
    case 'choice':
      return (
        <div className="flex flex-col gap-1.5">
          <span className="text-caption text-muted">{field.label}</span>
          <div className="flex flex-wrap gap-1.5">
            {field.options.map((option) => (
              <Chip key={option.value} on={(value ?? field.default) === option.value} onClick={() => onChange(option.value)}>
                {option.label}
              </Chip>
            ))}
          </div>
        </div>
      );
    case 'toggle':
      return (
        <Checkbox checked={value === undefined ? field.default : value === true} onCheckedChange={onChange}>
          {field.label}
        </Checkbox>
      );
  }
}

/** Every action from the modules that are on, grouped by module. v1.1 actions show as coming later. */
function ActionPicker({ modules, onPick, onClose }: { modules: ModuleState[]; onPick: (action: ModuleAction) => void; onClose: () => void }) {
  const offering = modules.filter((m) => m.actions.length > 0);
  return (
    <Dialog title="Add a step" onClose={onClose} actions={<Button onClick={onClose}>Cancel</Button>}>
      <div className="-mx-1 flex max-h-[420px] flex-col gap-4 overflow-y-auto px-1">
        {offering.map((module) => (
          <div key={module.id} className="flex flex-col gap-1">
            <span className="text-caption font-semibold text-muted">
              {module.name}
              {!module.on && ' · turned off in Settings'}
            </span>
            {module.actions.map((action) => {
              const later = action.release !== 'v1';
              return (
                <button
                  key={action.kind}
                  disabled={later || !module.on}
                  onClick={() => onPick(action)}
                  className="flex items-center justify-between px-2 py-1.5 text-left text-ink cut-sm hover:bg-raised disabled:opacity-50 disabled:hover:bg-transparent"
                >
                  {action.name}
                  {later && <span className="text-caption text-muted">Comes in v1.1</span>}
                </button>
              );
            })}
          </div>
        ))}
      </div>
    </Dialog>
  );
}
