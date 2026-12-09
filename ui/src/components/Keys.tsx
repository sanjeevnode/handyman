import { cn } from '@/lib/utils';

/** A keyboard shortcut as keycaps: "Win+Ctrl+Alt+C" shows four keys. */
export function Keys({ keys, className }: { keys: string; className?: string }) {
  const parts = keys
    .split('+')
    .map((part) => part.trim())
    .filter(Boolean);
  if (parts.length === 0) return null;
  return (
    <span className={cn('inline-flex items-center gap-1', className)} aria-label={parts.join(' ')}>
      {parts.map((part, index) => (
        <kbd key={index} className="keycap">
          {part}
        </kbd>
      ))}
    </span>
  );
}
