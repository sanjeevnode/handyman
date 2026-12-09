import { Check } from 'lucide-react';
import type { ReactNode } from 'react';

import { cn } from '@/lib/utils';

type CheckboxProps = {
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
  children?: ReactNode;
  label?: string;
  disabled?: boolean;
  className?: string;
};

/** A tick: Teal with a white tick when on, outlined in Light Grey at 55% when off. */
export function Checkbox({ checked, onCheckedChange, children, label, disabled, className }: CheckboxProps) {
  return (
    <label className={cn('inline-flex items-center gap-2.5', disabled && 'opacity-50', className)}>
      <button
        type="button"
        role="checkbox"
        aria-checked={checked}
        aria-label={label}
        disabled={disabled}
        onClick={() => onCheckedChange(!checked)}
        className={cn(
          'grid size-[18px] shrink-0 place-items-center cut-sm',
          checked ? 'bg-action text-white' : 'border border-off bg-transparent',
        )}
      >
        {checked && <Check className="size-3.5" strokeWidth={3} />}
      </button>
      {children}
    </label>
  );
}
