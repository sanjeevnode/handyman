import { invoke } from '@tauri-apps/api/core';
import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from 'react';

import { UI_MODULES } from '@/modules';
import { inApp } from '@/lib/tauri';

export type ModuleAction = {
  kind: string;
  name: string;
  release: 'v1' | 'v1.1';
  guard: 'none' | 'preview' | 'confirm';
  needsAdmin: boolean;
};

/** A module as the app reports it. In a plain browser only id, name and on are known. */
export type ModuleState = {
  id: string;
  name: string;
  summary?: string;
  phase?: number;
  onByDefault?: boolean;
  on: boolean;
  actions: ModuleAction[];
};

type ModulesContextValue = {
  modules: ModuleState[];
  isOn: (id: string) => boolean;
  setOn: (id: string, on: boolean) => Promise<void>;
  problem: string | null;
};

const ModulesContext = createContext<ModulesContextValue | null>(null);

const browserList = (): ModuleState[] => UI_MODULES.map(({ id, name }) => ({ id, name, on: true, actions: [] }));

/** Loads which modules are on and lets any screen turn one on or off. */
export function ModulesProvider({ children }: { children: ReactNode }) {
  const [modules, setModules] = useState<ModuleState[]>(browserList);
  const [problem, setProblem] = useState<string | null>(null);

  const load = useCallback(async () => {
    if (!inApp) return;
    try {
      setModules(await invoke<ModuleState[]>('modules_list'));
      setProblem(null);
    } catch (err) {
      setProblem(`Couldn't read the modules: ${String(err)}`);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const setOn = useCallback(
    async (id: string, on: boolean) => {
      if (!inApp) {
        setModules((list) => list.map((m) => (m.id === id ? { ...m, on } : m)));
        return;
      }
      try {
        await invoke('set_module_on', { id, on });
        await load();
      } catch (err) {
        setProblem(`Couldn't change that module: ${String(err)}`);
      }
    },
    [load],
  );

  const value = useMemo<ModulesContextValue>(
    () => ({ modules, isOn: (id) => modules.some((m) => m.id === id && m.on), setOn, problem }),
    [modules, setOn, problem],
  );

  return <ModulesContext.Provider value={value}>{children}</ModulesContext.Provider>;
}

export function useModules() {
  const value = useContext(ModulesContext);
  if (!value) throw new Error('useModules needs ModulesProvider');
  return value;
}
