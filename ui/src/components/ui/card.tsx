import type { HTMLAttributes } from 'react';

import { cn } from '@/lib/utils';

/** A card: Light Grey at 4% over the page, a 10% border and 10px cut corners. */
export function Card({ className, ...props }: HTMLAttributes<HTMLElement>) {
  return <section className={cn('border border-line-card bg-card cut-lg', className)} {...props} />;
}
