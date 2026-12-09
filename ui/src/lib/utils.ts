import { clsx, type ClassValue } from 'clsx';
import { twMerge } from 'tailwind-merge';

/** Joins class names and lets later Tailwind classes win, as shadcn/ui expects. */
export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}
