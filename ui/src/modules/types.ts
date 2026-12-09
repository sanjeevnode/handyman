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

type Option = { value: string; label: string };

/** A step's settings, by name. */
export type Settings = Record<string, unknown>;

/** What every setting can have: shown only `when` the rest of the settings call for it. */
type Shared = { when?: (settings: Settings) => boolean };

/**
 * One setting of an action, as the task editor shows it. `key` is the setting's name in
 * the recipe, as the Rust module reads it. A setting left empty is left out of the recipe.
 */
export type Field = Shared &
  (
  /** "Older than N days". With `optional`, a tick turns it on and off. */
  | { key: string; type: 'days'; label: string; default: number; optional?: boolean }
  | { key: string; type: 'number'; label: string; suffix?: string; min?: number; max?: number; default?: number; optional?: boolean }
  /** With `browse`, a Browse button picks a file or a folder with Windows' own picker. */
  | {
      key: string;
      type: 'text';
      label: string | ((settings: Settings) => string);
      placeholder?: string | ((settings: Settings) => string);
      optional?: boolean;
      mono?: boolean;
      browse?: 'file' | 'folder' | ((settings: Settings) => 'file' | 'folder' | undefined);
    }
  /**
   * A list of folders or other strings, one per line. With `suggest`, the module's
   * suggestions for this setting (such as the code folders on this PC) show below it.
   */
  | { key: string; type: 'lines'; label: string; placeholder?: string; optional?: boolean; suggest?: boolean }
  /** Pick any number. `optional`: none picked means "all". */
  | { key: string; type: 'choices'; label: string; options: Option[]; optional?: boolean }
  /** Pick one. */
  | { key: string; type: 'choice'; label: string; options: Option[]; default: string }
  | { key: string; type: 'toggle'; label: string; default: boolean }
  );

/** How the task editor shows one action. */
export type ActionUi = {
  fields: Field[];
  /** The action as the end of "…, then …", such as "clear the Temp folder". */
  phrase: (settings: Record<string, unknown>) => string;
  /** What it takes, in a few words for a task's line in a list, such as "Files older than 2 days". */
  detail?: (settings: Record<string, unknown>) => string;
  /**
   * Exactly what will happen, shown under the settings before saving, such as the command
   * a task runs. Null while there is nothing to show yet.
   */
  exact?: (settings: Settings) => { lines: string[]; note: string } | null;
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
  /** How the task editor shows this module's actions, by action kind. */
  actions?: Record<string, ActionUi>;
};
