import type { InputHTMLAttributes, TextareaHTMLAttributes } from 'react';

import { cn } from '@/lib/utils';

const box =
  'border border-field bg-chrome px-2.5 text-body text-ink cut-sm placeholder:text-disabled-ink focus:border-action-text focus:outline-none disabled:opacity-50';

/** A text box: the chrome colour, a Light Grey 45% border, Teal when typing in it. */
export function Input({ className, ...props }: InputHTMLAttributes<HTMLInputElement>) {
  return <input className={cn(box, 'h-8', className)} {...props} />;
}

export function Textarea({ className, ...props }: TextareaHTMLAttributes<HTMLTextAreaElement>) {
  return <textarea className={cn(box, 'min-h-16 resize-y py-1.5', className)} {...props} />;
}
