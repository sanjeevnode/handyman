import type { LucideIcon } from 'lucide-react';

import { cn } from '@/lib/utils';

export type NavItem = { id: string; label: string; icon: LucideIcon };

type SideNavProps = { items: NavItem[]; footer: NavItem[]; current: string; onSelect: (id: string) => void };

/** The side menu, as in Windows 11: the selected item gets a light surface and a Plum marker. */
export function SideNav({ items, footer, current, onSelect }: SideNavProps) {
  const item = ({ id, label, icon: Icon }: NavItem) => {
    const selected = id === current;
    return (
      <button
        key={id}
        type="button"
        aria-current={selected ? 'page' : undefined}
        onClick={() => onSelect(id)}
        className={cn(
          'relative flex h-9 items-center gap-3 rounded-[var(--radius-control)] px-3 text-left text-body transition-colors duration-150',
          selected ? 'bg-selected text-ink' : 'text-soft hover:bg-hover hover:text-ink',
        )}
      >
        {selected && <span className="absolute top-1/2 left-0 h-4 w-[3px] -translate-y-1/2 rounded-full bg-brand-light" aria-hidden />}
        <Icon className="size-[18px] shrink-0" strokeWidth={1.5} aria-hidden />
        {label}
      </button>
    );
  };
  return (
    <nav aria-label="Handyman sections" className="flex w-[240px] shrink-0 flex-col gap-0.5 bg-chrome px-2 pt-2 pb-3">
      {items.map(item)}
      <span className="flex-1" />
      {footer.map(item)}
    </nav>
  );
}
