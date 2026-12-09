import type { LucideIcon } from 'lucide-react';

import { cn } from '@/lib/utils';

export type NavItem = { id: string; label: string; icon: LucideIcon };

type SideNavProps = { items: NavItem[]; current: string; onSelect: (id: string) => void };

/** The side menu: core screens, then the screens of the modules that are on. The selected item is Plum. */
export function SideNav({ items, current, onSelect }: SideNavProps) {
  return (
    <nav aria-label="Handyman sections" className="flex w-[216px] shrink-0 flex-col gap-0.5 bg-chrome px-2 py-3">
      <div className="flex items-center gap-2.5 px-2.5 pt-1 pb-4">
        <span className="flex size-6 items-center justify-center bg-brand text-[13px] font-bold text-white cut-md">H</span>
        <span className="text-[15px] font-semibold text-ink">Handyman</span>
      </div>
      {items.map(({ id, label, icon: Icon }) => {
        const selected = id === current;
        return (
          <button
            key={id}
            type="button"
            aria-current={selected ? 'page' : undefined}
            onClick={() => onSelect(id)}
            className={cn(
              'flex h-9 items-center gap-2.5 px-2.5 text-left text-body cut-sm',
              selected ? 'bg-brand font-semibold text-white' : 'text-muted hover:bg-raised/60 hover:text-ink',
            )}
          >
            <Icon size={18} strokeWidth={2} aria-hidden />
            {label}
          </button>
        );
      })}
    </nav>
  );
}
