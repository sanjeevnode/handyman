import type { InputHTMLAttributes, SelectHTMLAttributes, TextareaHTMLAttributes } from 'react';

import { cn } from '@/lib/utils';

const box =
  'rounded-[var(--radius-control)] border border-field bg-raised px-2.5 text-body text-ink placeholder:text-muted transition-colors duration-150 hover:bg-[#3a3a3e] focus:border-action-text focus:bg-page focus:shadow-[inset_0_-2px_0_0_var(--color-action-text)] focus:outline-none disabled:opacity-50';

/** A text box: a raised surface with a hairline, and a Teal edge and underline while it has focus, as in Windows 11. */
export function Input({ className, ...props }: InputHTMLAttributes<HTMLInputElement>) {
  return <input className={cn(box, 'h-8', className)} {...props} />;
}

export function Textarea({ className, ...props }: TextareaHTMLAttributes<HTMLTextAreaElement>) {
  return <textarea className={cn(box, 'min-h-16 resize-y py-1.5', className)} {...props} />;
}

/** A drop-down list, drawn by Windows when it opens. */
export function Select({ className, children, ...props }: SelectHTMLAttributes<HTMLSelectElement>) {
  return (
    <select className={cn(box, 'h-8 pr-8', className)} {...props}>
      {children}
    </select>
  );
}
