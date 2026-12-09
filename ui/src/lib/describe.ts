import { triggerText } from '@/lib/format';
import type { Recipe } from '@/lib/types';
import { actionUi } from '@/modules';

/**
 * When a task runs, without its shortcut, which shows as keycaps: "When the PC starts".
 * Empty for a task that only runs with its shortcut.
 */
export function runsText(recipe: Recipe): string {
  const triggers = recipe.when.filter((trigger) => trigger.type !== 'shortcut');
  if (triggers.length === 0 || triggers.every((trigger) => trigger.type === 'button')) {
    return shortcutOf(recipe) ? '' : 'Only when you run it';
  }
  return triggers
    .filter((trigger) => trigger.type !== 'button')
    .map(triggerText)
    .join(', or ');
}

/** The keyboard shortcut that runs a task, if it has one. */
export function shortcutOf(recipe: Recipe): string | null {
  for (const trigger of recipe.when) {
    if (trigger.type === 'shortcut' && trigger.keys.trim()) return trigger.keys.trim();
  }
  return null;
}

/** What a task does, in a few words: its one step's detail, or how many steps it has. */
export function doesText(recipe: Recipe): string {
  if (recipe.do.length === 1) {
    const step = recipe.do[0];
    const ui = actionUi(step.type);
    if (ui?.detail) return ui.detail(step);
    if (ui) return capital(ui.phrase(step));
  }
  return `${recipe.do.length} steps`;
}

function capital(text: string) {
  return text ? text[0].toUpperCase() + text.slice(1) : text;
}
