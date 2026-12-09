import { cva, type VariantProps } from 'class-variance-authority';
import type { ButtonHTMLAttributes } from 'react';

import { cn } from '@/lib/utils';

/**
 * Buttons, as in Windows 11.
 * main: Teal, the one thing to do on a screen. normal: everyday actions, a raised surface
 * with a hairline. danger: Brick, only for deleting. quiet: no fill until hovered.
 */
const buttonVariants = cva(
  'inline-flex items-center justify-center gap-2 whitespace-nowrap rounded-[var(--radius-control)] text-body transition-[background-color,color,border-color,transform] duration-150 ease-[var(--ease-out)] active:scale-[0.98] disabled:pointer-events-none disabled:border-transparent disabled:bg-disabled disabled:text-disabled-ink [&_svg]:size-4 [&_svg]:shrink-0',
  {
    variants: {
      variant: {
        main: 'border border-action-edge bg-action font-medium text-white hover:bg-action-hover',
        normal: 'border border-field bg-raised text-ink hover:bg-[#3c3c41]',
        danger: 'border border-danger-edge bg-danger font-medium text-white hover:bg-[#c42a1e]',
        quiet: 'border border-transparent bg-transparent text-soft hover:bg-hover hover:text-ink',
      },
      size: {
        md: 'h-8 px-3',
        sm: 'h-7 px-2.5 text-[13px]',
        icon: 'size-8',
      },
    },
    defaultVariants: { variant: 'normal', size: 'md' },
  },
);

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & VariantProps<typeof buttonVariants>;

export function Button({ className, variant, size, type = 'button', ...props }: ButtonProps) {
  return <button type={type} className={cn(buttonVariants({ variant, size }), className)} {...props} />;
}
