import { cva, type VariantProps } from 'class-variance-authority';
import type { ButtonHTMLAttributes } from 'react';

import { cn } from '@/lib/utils';

/**
 * Buttons from the design system. Filled buttons have a darker bottom edge.
 * main: Teal, the one thing to do on a screen. normal: everyday actions.
 * danger: Brick, only for deleting or force-closing. quiet: Teal text, no fill.
 */
const buttonVariants = cva(
  'inline-flex items-center justify-center gap-1.5 whitespace-nowrap cut-md text-body transition-colors disabled:pointer-events-none disabled:bg-disabled disabled:text-disabled-ink disabled:shadow-none [&_svg]:size-4 [&_svg]:shrink-0',
  {
    variants: {
      variant: {
        main: 'bg-action font-semibold text-white shadow-[inset_0_-2px_0_var(--color-action-edge)] hover:bg-action-hover',
        normal: 'bg-raised text-ink shadow-[inset_0_-2px_0_var(--color-raised-edge)] hover:brightness-110',
        danger: 'bg-danger font-semibold text-white shadow-[inset_0_-2px_0_var(--color-danger-edge)] hover:brightness-110',
        quiet: 'bg-transparent font-semibold text-action-text hover:bg-action-tint',
      },
      size: {
        md: 'h-8 px-3.5',
        sm: 'h-7 px-3 text-[13px]',
      },
    },
    defaultVariants: { variant: 'normal', size: 'md' },
  },
);

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & VariantProps<typeof buttonVariants>;

export function Button({ className, variant, size, type = 'button', ...props }: ButtonProps) {
  return <button type={type} className={cn(buttonVariants({ variant, size }), className)} {...props} />;
}
