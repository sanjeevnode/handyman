import { createContext, useContext } from 'react';

/** Where the window is. A task's screen and its check open on that task; a new task has no id. */
export type Route = { page: string } | { page: 'task'; taskId: number | null } | { page: 'check'; taskId: number };

type Nav = { route: Route; go: (route: Route) => void };

export const NavContext = createContext<Nav | null>(null);

export function useNav(): Nav {
  const nav = useContext(NavContext);
  if (!nav) throw new Error('useNav needs NavContext');
  return nav;
}
