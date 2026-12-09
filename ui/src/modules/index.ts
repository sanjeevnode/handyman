import { cleaning } from './cleaning';
import { custom } from './custom';
import { devCleaning } from './dev-cleaning';
import { organising } from './organising';
import { power } from './power';
import { shortcuts } from './shortcuts';
import { ssh } from './ssh';
import type { UiModule } from './types';

/**
 * Every module's interface half, in the same order as `modules/all` in Rust.
 * To add a module, make its folder here and add it to this list.
 */
export const UI_MODULES: UiModule[] = [cleaning, devCleaning, organising, power, shortcuts, ssh, custom];

export type { ActionUi, Field, ModulePage, UiModule } from './types';

/** How the task editor shows an action, from whichever module owns it. */
export function actionUi(kind: string) {
  for (const module of UI_MODULES) {
    const ui = module.actions?.[kind];
    if (ui) return ui;
  }
  return undefined;
}
