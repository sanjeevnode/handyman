import type { LucideIcon } from 'lucide-react';
import type { ComponentType } from 'react';

/** A screen a module adds to the side menu. */
export type ModulePage = {
  /** Unique across the app, such as "memory". */
  id: string;
  label: string;
  icon: LucideIcon;
  Component: ComponentType;
};

/**
 * The interface half of a module. The Rust half (in `modules/<id>` at the repo root) owns
 * the name, summary and actions; the app sends those. `name` here is only used when the
 * screens are opened in a plain browser.
 */
export type UiModule = {
  /** The same id as the Rust module. */
  id: string;
  name: string;
  pages: ModulePage[];
};
