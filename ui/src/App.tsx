import { Clock, House, ListChecks, SlidersHorizontal } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';

import { SideNav } from '@/components/SideNav';
import { TitleBar } from '@/components/TitleBar';
import { api } from '@/lib/api';
import { ModulesProvider, useModules } from '@/lib/modules';
import { NavContext, type Route } from '@/lib/nav';
import { UI_MODULES, isBuilt, type ModulePage } from '@/modules';
import { Activity } from '@/pages/Activity';
import { Check } from '@/pages/Check';
import { Home } from '@/pages/Home';
import { Settings } from '@/pages/Settings';
import { Setup } from '@/pages/Setup';
import { TaskDetails } from '@/pages/TaskDetails';
import { Tasks } from '@/pages/Tasks';
import { ConfirmBox } from '@/windows/ConfirmBox';
import { Quick, type QuickMode } from '@/windows/QuickMenu';

/** Screens that belong to the core and are always there. */
const CORE_FIRST: ModulePage[] = [
  { id: 'home', label: 'Home', icon: House, Component: Home },
  { id: 'tasks', label: 'Tasks', icon: ListChecks, Component: Tasks },
  { id: 'activity', label: 'Activity', icon: Clock, Component: Activity },
];
const CORE_LAST: ModulePage[] = [{ id: 'settings', label: 'Settings', icon: SlidersHorizontal, Component: Settings }];

function Shell() {
  const { isOn, modules } = useModules();
  const [route, setRoute] = useState<Route>({ page: 'home' });
  const [setupDone, setSetupDone] = useState<boolean | null>(null);
  const nav = useMemo(() => ({ route, go: setRoute }), [route]);

  useEffect(() => {
    api.setupDone().then(setSetupDone, () => setSetupDone(true));
  }, []);

  // Screens of modules that are on and built.
  const built = (id: string) => isBuilt(modules.find((m) => m.id === id)?.phase);
  const modulePages = UI_MODULES.filter((m) => isOn(m.id) && built(m.id)).flatMap((m) => m.pages);
  const pages = [...CORE_FIRST, ...modulePages, ...CORE_LAST];

  let screen;
  let current: string;
  if (route.page === 'task' && 'taskId' in route) {
    current = 'tasks';
    screen = <TaskDetails key={route.taskId ?? 'new'} taskId={route.taskId} copied={route.copied} imported={route.imported} />;
  } else if (route.page === 'check' && 'taskId' in route && route.taskId !== null) {
    current = 'tasks';
    screen = <Check key={route.taskId} taskId={route.taskId} />;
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
        {setupDone === false ? (
          <main className="min-h-0 flex-1 overflow-y-auto overscroll-contain">
            <Setup onDone={() => setSetupDone(true)} />
          </main>
        ) : (
          <div className="flex min-h-0 flex-1">
            <SideNav
              items={[...CORE_FIRST, ...modulePages]}
              footer={CORE_LAST}
              current={current}
              onSelect={(page) => setRoute({ page })}
            />
            <main className="min-w-0 flex-1 overflow-y-auto overscroll-contain rounded-tl-[var(--radius-card)] border-t border-l border-line bg-page">
              {setupDone && screen}
            </main>
          </div>
        )}
      </div>
    </NavContext.Provider>
  );
}

/**
 * Handyman has three windows on one page: the main window, the confirmation box
 * (`#confirm`) and the quick menu (`#quick=menu` or `#quick=timer`).
 */
export function App() {
  const hash = location.hash;
  if (hash.startsWith('#confirm')) return <ConfirmBox />;
  if (hash.startsWith('#quick')) {
    const mode: QuickMode = hash.includes('timer') ? 'timer' : 'menu';
    return <Quick initial={mode} />;
  }
  return (
    <ModulesProvider>
      <Shell />
    </ModulesProvider>
  );
}
