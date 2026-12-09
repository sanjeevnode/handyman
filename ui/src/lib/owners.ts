import { FolderCode, FolderInput, KeyRound, Keyboard, ListChecks, Power, SquareTerminal, Trash2, type LucideIcon } from 'lucide-react';

import type { ModuleState } from '@/lib/modules';
import type { Recipe } from '@/lib/types';

const ICONS: Record<string, LucideIcon> = {
  cleaning: Trash2,
  'dev-cleaning': FolderCode,
  organising: FolderInput,
  power: Power,
  shortcuts: Keyboard,
  ssh: KeyRound,
  custom: SquareTerminal,
};

/** The module that owns a task's first step: it decides the task's tab and icon. */
export function ownerOf(recipe: Recipe | null, modules: ModuleState[]): ModuleState | undefined {
  const kind = recipe?.do[0]?.type;
  return modules.find((module) => module.actions.some((action) => action.kind === kind));
}

export function iconFor(moduleId: string | undefined): LucideIcon {
  return (moduleId && ICONS[moduleId]) || ListChecks;
}

/** Every action, with its module, by kind. */
export function actionsByKind(modules: ModuleState[]) {
  return new Map(modules.flatMap((module) => module.actions.map((action) => [action.kind, { ...action, module }] as const)));
}
