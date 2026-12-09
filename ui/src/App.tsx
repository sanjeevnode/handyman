import { Clock, House, ListChecks, SlidersHorizontal } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';

import { SideNav } from '@/components/SideNav';
import { TitleBar } from '@/components/TitleBar';
import { api, onOpenScreen } from '@/lib/api';
import { ModulesProvider, useModules } from '@/lib/modules';
import { NavContext, type Route } from '@/lib/nav';
import { UI_MODULES, type ModulePage } from '@/modules';
import { Activity } from '@/pages/Activity';
import { Home } from '@/pages/Home';
import { Preview } from '@/pages/Preview';
import { Settings } from '@/pages/Settings';
import { TaskEditor } from '@/pages/TaskEditor';
import { Tasks } from '@/pages/Tasks';

/** Screens that belong to the core and are always there. */
const CORE_FIRST: ModulePage[] = [
  { id: 'home', label: 'Home', icon: House, Component: Home },
  { id: 'tasks', label: 'Tasks', icon: ListChecks, Component: Tasks },
  { id: 'activity', label: 'Activity', icon: Clock, Component: Activity },
];
const CORE_LAST: ModulePage[] = [{ id: 'settings', label: 'Settings', icon: SlidersHorizontal, Component: Settings }];

function Shell() {
  const { isOn } = useModules();
  const [route, setRoute] = useState<Route>({ page: 'home' });
  const nav = useMemo(() => ({ route, go: setRoute }), [route]);

  // A keyboard shortcut can open the window on a screen, such as a task's preview.
  useEffect(() => {
    const open = () => void api.takeScreen().then((screen) => screen && setRoute(screen), () => {});
    open();
    return onOpenScreen(open);
  }, []);

  const pages = [...CORE_FIRST, ...UI_MODULES.filter((m) => isOn(m.id)).flatMap((m) => m.pages), ...CORE_LAST];

  let screen;
  let current: string;
  if (route.page === 'task-edit' && 'taskId' in route) {
    current = 'tasks';
    screen = <TaskEditor key={route.taskId ?? 'new'} taskId={route.taskId} />;
  } else if (route.page === 'preview' && 'taskId' in route && route.taskId !== null) {
    current = 'tasks';
    screen = <Preview key={route.taskId} taskId={route.taskId} />;
  } else {
    // If the module behind the open screen was just turned off, fall back to Home.
    const page = pages.find((p) => p.id === route.page) ?? pages[0];
    current = page.id;
    screen = <page.Component />;
  }

  return (
    <NavContext.Provider value={nav}>
      <div className="flex h-full flex-col">
        <TitleBar />
        <div className="flex min-h-0 flex-1">
          <SideNav items={pages} current={current} onSelect={(page) => setRoute({ page })} />
          <main className="min-w-0 flex-1 overflow-y-auto p-6">{screen}</main>
        </div>
      </div>
    </NavContext.Provider>
  );
}

export function App() {
  return (
    <ModulesProvider>
      <Shell />
    </ModulesProvider>
  );
}
