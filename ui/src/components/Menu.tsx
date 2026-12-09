import { ChevronDown } from 'lucide-react';
import { useEffect, useRef, useState, type ReactNode } from 'react';

import { Button } from '@/components/ui/button';
import { cn } from '@/lib/utils';

export type MenuItem = { label: string; onSelect: () => void };

/** A button that opens a short list of choices below it. Escape or a click elsewhere closes it. */
export function MenuButton({
  label,
  icon,
  items,
  align = 'end',
  size = 'md',
}: {
  label: string;
  icon?: ReactNode;
  items: MenuItem[];
  align?: 'start' | 'end';
  size?: 'md' | 'sm';
}) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const away = (event: MouseEvent) => {
      if (!box.current?.contains(event.target as Node)) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => event.key === 'Escape' && setOpen(false);
    window.addEventListener('mousedown', away);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', away);
      window.removeEventListener('keydown', onKey);
    };
  }, [open]);

  return (
    <div ref={box} className="relative">
      <Button size={size} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen((on) => !on)}>
        {icon}
        {label}
        <ChevronDown className="text-muted" aria-hidden />
      </Button>
      {open && (
        <div
          role="menu"
          className={cn(
            'absolute top-full z-40 mt-1 flex min-w-[220px] flex-col rounded-[var(--radius-card)] border border-field bg-card p-1 shadow-[0_8px_24px_rgb(0_0_0/0.4)]',
            align === 'end' ? 'right-0' : 'left-0',
          )}
        >
          {items.map((item) => (
            <button
              key={item.label}
              type="button"
              role="menuitem"
              className="flex h-8 items-center rounded-[var(--radius-control)] px-3 text-left text-body text-ink transition-colors hover:bg-hover focus:bg-hover focus:outline-none"
              onClick={() => {
                setOpen(false);
                item.onSelect();
              }}
            >
              {item.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
