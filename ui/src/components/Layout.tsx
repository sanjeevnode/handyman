import { ChevronRight, type LucideIcon } from 'lucide-react';
import type { ReactNode } from 'react';

import { Card } from '@/components/ui/card';
import { cn } from '@/lib/utils';

/** The top of a screen: where it sits, its title, a line about it, and its actions. */
export function PageHeader({
  title,
  description,
  back,
  actions,
}: {
  title: ReactNode;
  description?: ReactNode;
  back?: { label: string; onClick: () => void };
  actions?: ReactNode;
}) {
  return (
    <header className="flex flex-col gap-1">
      {back && (
        <button
          type="button"
          onClick={back.onClick}
          className="flex items-center gap-1 self-start text-body text-soft transition-colors hover:text-ink"
        >
          {back.label}
          <ChevronRight className="size-3.5 text-muted" aria-hidden />
        </button>
      )}
      <div className="flex flex-wrap items-end gap-4">
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <h1 className="m-0 font-display text-title">{title}</h1>
          {description && <p className="m-0 text-soft">{description}</p>}
        </div>
        {actions && <div className="flex items-center gap-2">{actions}</div>}
      </div>
    </header>
  );
}

/** A screen's width and spacing. */
export function Page({ children, className }: { children: ReactNode; className?: string }) {
  return <div className={cn('mx-auto flex w-full max-w-[1040px] flex-col gap-8 px-8 pt-6 pb-10', className)}>{children}</div>;
}

/** A group of settings or items: a small heading above one card of rows. */
export function Group({
  title,
  description,
  actions,
  children,
  className,
}: {
  title?: string;
  description?: ReactNode;
  actions?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <section className={cn('flex flex-col gap-2', className)}>
      {(title || actions) && (
        <div className="flex items-end gap-4">
          <div className="flex min-w-0 flex-1 flex-col">
            {title && <h2 className="m-0 text-body font-semibold">{title}</h2>}
            {description && <p className="m-0 text-caption text-muted">{description}</p>}
          </div>
          {actions}
        </div>
      )}
      <Card className="overflow-hidden">{children}</Card>
    </section>
  );
}

/**
 * One row in a group, as in Windows Settings: an icon, a title and a line about it on the
 * left, and its control on the right. Rows with `onClick` open something.
 */
export function Row({
  icon: Icon,
  title,
  description,
  children,
  onClick,
  className,
  below,
}: {
  icon?: LucideIcon;
  title: ReactNode;
  description?: ReactNode;
  children?: ReactNode;
  onClick?: () => void;
  className?: string;
  /** More settings that belong to this row, shown under it. */
  below?: ReactNode;
}) {
  const body = (
    <>
      {Icon && <Icon className="size-5 shrink-0 text-soft" strokeWidth={1.5} aria-hidden />}
      <div className="flex min-w-0 flex-1 flex-col">
        <span className="text-ink">{title}</span>
        {description && <span className="text-caption text-muted">{description}</span>}
      </div>
      {children && (
        <div className="flex shrink-0 items-center gap-2" onClick={(event) => onClick && event.stopPropagation()}>
          {children}
        </div>
      )}
      {onClick && <ChevronRight className="size-4 shrink-0 text-muted" aria-hidden />}
    </>
  );
  const rowClass = cn('flex min-h-16 w-full items-center gap-4 px-4 py-3 text-left', className);
  return (
    <div className="border-b border-line last:border-b-0">
      {onClick ? (
        <div
          role="button"
          tabIndex={0}
          onClick={onClick}
          onKeyDown={(event) => {
            if (event.target === event.currentTarget && (event.key === 'Enter' || event.key === ' ')) {
              event.preventDefault();
              onClick();
            }
          }}
          className={cn(rowClass, 'transition-colors duration-150 hover:bg-hover')}
        >
          {body}
        </div>
      ) : (
        <div className={rowClass}>{body}</div>
      )}
      {below && <div className="flex flex-col gap-3 px-4 pb-4 pl-[52px]">{below}</div>}
    </div>
  );
}

/** A short message in a card, such as an empty list. */
export function Empty({ title, children, action }: { title: string; children?: ReactNode; action?: ReactNode }) {
  return (
    <Card className="flex flex-col items-start gap-2 px-6 py-8">
      <h2 className="m-0 text-body font-semibold">{title}</h2>
      {children && <p className="m-0 max-w-[560px] text-soft">{children}</p>}
      {action && <div className="mt-2">{action}</div>}
    </Card>
  );
}
