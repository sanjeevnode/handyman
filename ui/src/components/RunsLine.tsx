import { Keys } from '@/components/Keys';
import { runsText, shortcutOf } from '@/lib/describe';
import { when } from '@/lib/format';
import type { Recipe } from '@/lib/types';

/**
 * When a task runs, in one line: its next time or what starts it, then its keyboard
 * shortcut as keycaps. `then` adds more after a dot, such as what the task does.
 */
export function RunsLine({ recipe, nextRun, then }: { recipe: Recipe; nextRun?: string | null; then?: string }) {
  const keys = shortcutOf(recipe);
  const text = nextRun ? when(nextRun) : runsText(recipe);
  const parts = [text, then].filter(Boolean).join(' · ');
  return (
    <span className="inline-flex flex-wrap items-center gap-x-2 gap-y-1">
      {keys && <Keys keys={keys} className="[&_kbd]:h-5 [&_kbd]:min-w-5 [&_kbd]:px-1.5 [&_kbd]:text-[11px]" />}
      {parts && <span>{parts}</span>}
    </span>
  );
}
