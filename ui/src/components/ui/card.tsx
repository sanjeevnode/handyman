import type { HTMLAttributes } from 'react';

import { cn } from '@/lib/utils';

/** A card: one step up from the page, with a hairline edge and 8px corners. */
export function Card({ className, ...props }: HTMLAttributes<HTMLElement>) {
  return <section className={cn('rounded-[var(--radius-card)] border border-line-card bg-card', className)} {...props} />;
}
