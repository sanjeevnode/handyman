import { Clock, House, ListChecks, SlidersHorizontal } from 'lucide-react';
import { useState } from 'react';

import { SideNav } from '@/components/SideNav';
import { TitleBar } from '@/components/TitleBar';
import { ModulesProvider, useModules } from '@/lib/modules';
import { UI_MODULES, type ModulePage } from '@/modules';
import { Activity } from '@/pages/Activity';
import { Home } from '@/pages/Home';
import { Settings } from '@/pages/Settings';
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
  const [current, setCurrent] = useState('home');

  const pages = [...CORE_FIRST, ...UI_MODULES.filter((m) => isOn(m.id)).flatMap((m) => m.pages), ...CORE_LAST];
  // If the module behind the open screen was just turned off, fall back to Home.
  const page = pages.find((p) => p.id === current) ?? pages[0];
  const { Component } = page;

  return (
    <div className="flex h-full flex-col">
      <TitleBar />
      <div className="flex min-h-0 flex-1">
        <SideNav items={pages} current={page.id} onSelect={setCurrent} />
        <main className="min-w-0 flex-1 overflow-y-auto p-6">
          <Component />
        </main>
      </div>
    </div>
  );
}

export function App() {
  return (
    <ModulesProvider>
      <Shell />
    </ModulesProvider>
  );
}
