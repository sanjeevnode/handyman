import { FolderOpen, Plus } from 'lucide-react';
import { useEffect, useState, type ReactNode } from 'react';

import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input, Textarea } from '@/components/ui/input';
import { api } from '@/lib/api';
import type { Step } from '@/lib/types';
import { cn } from '@/lib/utils';
import { actionUi, type Field } from '@/modules';

/** A toggle button in a row of choices, such as days of the week. */
export function Chip({ on, onClick, children }: { on: boolean; onClick: () => void; children: ReactNode }) {
  return (
    <button
      type="button"
      aria-pressed={on}
      onClick={onClick}
      className={cn(
        'h-7 rounded-[var(--radius-control)] border px-2.5 text-[13px] transition-colors duration-150',
        on
          ? 'border-action-text/50 bg-action-tint text-action-text'
          : 'border-field bg-raised text-soft hover:bg-[#3c3c41] hover:text-ink',
      )}
    >
      {children}
    </button>
  );
}

/** A new step of a kind, with each setting at its default. */
export function newStep(kind: string): Step {
  const step: Step = { type: kind };
  for (const field of actionUi(kind)?.fields ?? []) {
    if ('optional' in field && field.optional) continue;
    if (field.type === 'lines' || field.type === 'choices') step[field.key] = [];
    else if (field.type === 'text') step[field.key] = '';
    else if ('default' in field && field.default !== undefined) step[field.key] = field.default;
  }
  return step;
}

/** A step's settings, as its module describes them, and exactly what it will do. */
export function StepFields({ step, onChange }: { step: Step; onChange: (step: Step) => void }) {
  const ui = actionUi(step.type);
  const fields = (ui?.fields ?? []).filter((field) => !field.when || field.when(step));
  if (fields.length === 0) return null;
  const exact = ui?.exact?.(step);
  return (
    <div className="flex flex-col gap-3">
      {fields.map((field) => (
        <FieldInput
          key={field.key}
          kind={step.type}
          field={field}
          settings={step}
          value={step[field.key]}
          onChange={(value) => onChange({ ...step, [field.key]: value })}
        />
      ))}
      {exact && (
        <div className="flex max-w-[560px] flex-col gap-1.5">
          <span className="text-soft">What runs</span>
          <pre
            data-selectable
            className="m-0 overflow-x-auto rounded-[var(--radius-control)] border border-line bg-page px-3 py-2 font-mono text-code whitespace-pre-wrap [overflow-wrap:anywhere] text-ink"
          >
            {exact.lines.join('\n')}
          </pre>
          <span className="text-caption text-muted">{exact.note}</span>
        </div>
      )}
    </div>
  );
}

type FieldProps = { kind: string; field: Field; settings: Step; value: unknown; onChange: (value: unknown) => void };

function FieldInput({ kind, field, settings, value, onChange }: FieldProps) {
  switch (field.type) {
    case 'days':
    case 'number': {
      const on = typeof value === 'number';
      const fallback = field.default ?? 1;
      const suffix = field.type === 'days' ? 'days' : field.suffix;
      return (
        <div className="flex flex-wrap items-center gap-2">
          {field.optional ? (
            <Checkbox checked={on} onCheckedChange={(checked) => onChange(checked ? fallback : undefined)}>
              {field.label}
            </Checkbox>
          ) : (
            <span className="text-soft">{field.label}</span>
          )}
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
          {suffix && <span className="text-soft">{suffix}</span>}
        </div>
      );
    }
    case 'text': {
      const label = typeof field.label === 'function' ? field.label(settings) : field.label;
      const placeholder = typeof field.placeholder === 'function' ? field.placeholder(settings) : field.placeholder;
      const browse = typeof field.browse === 'function' ? field.browse(settings) : field.browse;
      const input = (
        <Input
          aria-label={browse ? label : undefined}
          className={cn('w-full', !browse && 'max-w-[560px]', field.mono && 'font-mono text-code')}
          placeholder={placeholder}
          value={typeof value === 'string' ? value : ''}
          onChange={(e) => onChange(e.target.value)}
        />
      );
      const heading = (
        <span className="text-soft">
          {label}
          {field.optional && <span className="text-muted"> (optional)</span>}
        </span>
      );
      if (!browse) {
        return (
          <label className="flex flex-col gap-1.5">
            {heading}
            {input}
          </label>
        );
      }
      const pick = () =>
        api
          .pickPath(browse === 'folder', browse === 'folder' ? `Pick the folder: ${label}` : `Pick the file: ${label}`)
          .then((path) => path && onChange(path))
          .catch(() => undefined);
      return (
        <div className="flex flex-col gap-1.5">
          {heading}
          <div className="flex max-w-[560px] gap-2">
            {input}
            <Button type="button" onClick={() => void pick()}>
              <FolderOpen className="size-4" />
              Browse
            </Button>
          </div>
        </div>
      );
    }
    case 'lines': {
      const lines = Array.isArray(value) ? (value as string[]) : [];
      return (
        <div className="flex flex-col gap-1.5">
          <label className="flex flex-col gap-1.5">
            <span className="text-soft">{field.label}</span>
            <Textarea
              className="w-full max-w-[560px] font-mono text-code"
              placeholder={field.placeholder}
              value={lines.join('\n')}
              onChange={(e) => onChange(e.target.value.split('\n'))}
            />
          </label>
          {field.suggest && (
            <Suggestions kind={kind} setting={field.key} have={lines} onAdd={(line) => onChange([...lines.filter((l) => l.trim()), line])} />
          )}
        </div>
      );
    }
    case 'choices': {
      const picked = Array.isArray(value) ? (value as string[]) : [];
      return (
        <div className="flex flex-col gap-1.5">
          <span className="text-soft">{field.label}</span>
          <div className="flex flex-wrap gap-1.5">
            {field.options.map((option) => (
              <Chip
                key={option.value}
                on={picked.includes(option.value)}
                onClick={() => onChange(picked.includes(option.value) ? picked.filter((v) => v !== option.value) : [...picked, option.value])}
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
          <span className="text-soft">{field.label}</span>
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

/** The module's suggestions for a list setting that aren't in it yet, each added with a click. */
function Suggestions({ kind, setting, have, onAdd }: { kind: string; setting: string; have: string[]; onAdd: (line: string) => void }) {
  const [found, setFound] = useState<string[]>([]);
  useEffect(() => {
    let live = true;
    api
      .suggestions(kind, setting)
      .then((values) => live && setFound(values))
      .catch(() => live && setFound([]));
    return () => {
      live = false;
    };
  }, [kind, setting]);

  const listed = new Set(have.map((line) => line.trim().toLowerCase()));
  const left = found.filter((value) => !listed.has(value.toLowerCase()));
  if (left.length === 0) return null;
  return (
    <div className="flex flex-wrap items-center gap-1.5">
      <span className="text-caption text-muted">Found on this PC</span>
      {left.map((value) => (
        <button
          key={value}
          type="button"
          onClick={() => onAdd(value)}
          className="inline-flex h-7 items-center gap-1 rounded-[var(--radius-control)] border border-field bg-raised px-2 font-mono text-code text-soft transition-colors duration-150 hover:bg-[#3c3c41] hover:text-ink"
        >
          <Plus size={14} strokeWidth={1.5} aria-hidden />
          {value}
        </button>
      ))}
    </div>
  );
}

/** Ready to save: list settings without blank lines, and empty optional settings left out. */
export function tidyStep(step: Step): Step {
  const clean: Step = { type: step.type };
  for (const [key, value] of Object.entries(step)) {
    if (key === 'type' || value === undefined || value === '') continue;
    clean[key] = Array.isArray(value) ? value.map((v) => (typeof v === 'string' ? v.trim() : v)).filter((v) => v !== '') : value;
  }
  return clean;
}
