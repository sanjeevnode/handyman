import { invoke } from '@tauri-apps/api/core';
import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from 'react';

import { MODULES as BROWSER_MODULES } from '@/lib/browser';
import { inApp } from '@/lib/tauri';

export type ModuleAction = {
  kind: string;
  name: string;
  release: 'v1' | 'v1.1';
  guard: 'none' | 'preview' | 'confirm';
  needsAdmin: boolean;
  /** It runs what the step says, such as a command. Such a task from a file stays off until turned on. */
  runsCode?: boolean;
};

/** A module as the app reports it. */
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
  /** Reads the modules again, such as after a restore changed which are on. */
  reload: () => Promise<void>;
  problem: string | null;
};

const ModulesContext = createContext<ModulesContextValue | null>(null);

/** In a plain browser, the stand-in's copy of the modules. */
const browserList = (): ModuleState[] => structuredClone(BROWSER_MODULES);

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
    () => ({ modules, isOn: (id) => modules.some((m) => m.id === id && m.on), setOn, reload: load, problem }),
    [modules, setOn, load, problem],
  );

  return <ModulesContext.Provider value={value}>{children}</ModulesContext.Provider>;
}

export function useModules() {
  const value = useContext(ModulesContext);
  if (!value) throw new Error('useModules needs ModulesProvider');
  return value;
}
