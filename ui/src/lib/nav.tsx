import { createContext, useContext } from 'react';

/** Where the window is. Screens with an id open on that task. */
export type Route =
  | { page: string }
  | { page: 'task-edit'; taskId: number | null }
  | { page: 'preview'; taskId: number };

type Nav = { route: Route; go: (route: Route) => void };

export const NavContext = createContext<Nav | null>(null);

export function useNav(): Nav {
  const nav = useContext(NavContext);
  if (!nav) throw new Error('useNav needs NavContext');
  return nav;
}
