import { disable, enable, isEnabled } from '@tauri-apps/plugin-autostart';
import { X } from 'lucide-react';
import { useEffect, useState } from 'react';

import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';
import { api, errorText } from '@/lib/api';
import { useModules, type ModuleState } from '@/lib/modules';
import { notBuiltYet } from '@/modules';
import { getAppInfo, inApp } from '@/lib/tauri';

export function Settings() {
  const [startWithWindows, setStartWithWindows] = useState(false);
  const [dataFolder, setDataFolder] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    if (!inApp) return;
    isEnabled().then(setStartWithWindows, (err: unknown) => setProblem(String(err)));
    getAppInfo().then((info) => setDataFolder(info?.dataFolder ?? null), () => undefined);
  }, []);

  async function changeStartWithWindows(on: boolean) {
    setProblem(null);
    try {
      if (on) await enable();
      else await disable();
      setStartWithWindows(await isEnabled());
    } catch (err) {
      setProblem(`Windows didn't accept the change: ${String(err)}`);
    }
  }

  return (
    <div className="flex max-w-[860px] flex-col gap-6">
      <h1 className="m-0 font-display text-title">Settings</h1>

      <Card className="overflow-hidden">
        <h2 className="m-0 border-b border-line px-4 py-3 text-subtitle">General</h2>
        <div className="flex items-center gap-4 px-4 py-2.5">
          <div className="flex min-w-0 flex-1 flex-col">
            <span>Start Handyman when Windows starts</span>
            <span className="text-caption text-muted">It starts quietly in the tray, without opening this window.</span>
          </div>
          <span className="w-6 text-right text-caption text-muted">{startWithWindows ? 'On' : 'Off'}</span>
          <Switch
            label="Start Handyman when Windows starts"
            checked={startWithWindows}
            disabled={!inApp}
            onCheckedChange={changeStartWithWindows}
          />
        </div>
        {problem && <p className="m-0 px-4 pb-3 text-caption text-danger-text">{problem}</p>}
      </Card>

      <NeverTouchCard />

      <ModulesCard />

      <Card className="flex flex-col gap-1 p-4">
        <h2 className="m-0 text-subtitle">Where Handyman keeps its data</h2>
        <span data-selectable className="font-mono text-code break-all text-soft">
          {dataFolder ?? (inApp ? '…' : 'Shown in the app')}
        </span>
        <span className="text-caption text-muted">One database file, handyman.db. Nothing leaves this PC.</span>
      </Card>
    </div>
  );
}

/** Folders and files Handyman never deletes or moves, on top of Windows' own folders. */
function NeverTouchCard() {
  const [list, setList] = useState<string[] | null>(null);
  const [path, setPath] = useState('');
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    api.neverTouch.list().then(setList, (error) => setProblem(errorText(error)));
  }, []);

  async function change(work: Promise<string[]>) {
    setProblem(null);
    try {
      setList(await work);
      setPath('');
    } catch (error) {
      setProblem(errorText(error));
    }
  }

  return (
    <Card className="overflow-hidden">
      <div className="flex flex-col gap-0.5 border-b border-line px-4 py-3">
        <h2 className="m-0 text-subtitle">Never touch</h2>
        <span className="text-caption text-muted">
          No task deletes or moves anything listed here, or anything inside a listed folder. Windows' own folders, Program Files and your user folder
          itself are always protected.
        </span>
      </div>
      {list?.length === 0 && <p className="m-0 border-b border-line px-4 py-2.5 text-caption text-muted">Nothing added yet.</p>}
      {list?.map((item) => (
        <div key={item} className="flex items-center gap-3 border-b border-line px-4 py-2">
          <span data-selectable className="min-w-0 flex-1 truncate font-mono text-code" title={item}>
            {item}
          </span>
          <Button size="sm" variant="quiet" aria-label={`Take ${item} off the list`} onClick={() => void change(api.neverTouch.remove(item))}>
            <X className="size-4" /> Remove
          </Button>
        </div>
      ))}
      <form
        className="flex items-center gap-2 px-4 py-3"
        onSubmit={(event) => {
          event.preventDefault();
          if (path.trim()) void change(api.neverTouch.add(path.trim()));
        }}
      >
        <Input
          className="flex-1 font-mono"
          placeholder="D:\Photos"
          aria-label="Folder or file to never touch"
          value={path}
          onChange={(event) => setPath(event.target.value)}
        />
        <Button type="submit" disabled={!path.trim()}>
          Add
        </Button>
      </form>
      {problem && <p className="m-0 px-4 pb-3 text-caption text-danger-text">{problem}</p>}
    </Card>
  );
}

/** Every module with a switch. Turning one off hides its screens and shortcuts and pauses tasks that use it. */
function ModulesCard() {
  const { modules, setOn, problem } = useModules();

  return (
    <Card className="overflow-hidden">
      <div className="flex flex-col gap-0.5 border-b border-line px-4 py-3">
        <h2 className="m-0 text-subtitle">Modules</h2>
        <span className="text-caption text-muted">
          Turn off what you don't need. Its screens and shortcuts hide, and tasks that use it pause until you turn it
          back on.
        </span>
      </div>
      {modules.map((module) => (
        <div key={module.id} className="flex items-center gap-4 border-b border-line px-4 py-2.5 last:border-b-0">
          <div className="flex min-w-0 flex-1 flex-col">
            <span>{module.name}</span>
            {module.summary && <span className="text-caption text-muted">{module.summary}</span>}
            <span className="text-caption text-muted">{describe(module)}</span>
          </div>
          <span className="w-6 text-right text-caption text-muted">{module.on ? 'On' : 'Off'}</span>
          <Switch label={module.name} checked={module.on} onCheckedChange={(on) => void setOn(module.id, on)} />
        </div>
      ))}
      {problem && <p className="m-0 px-4 py-3 text-caption text-danger-text">{problem}</p>}
    </Card>
  );
}

function describe(module: ModuleState) {
  if (module.phase === undefined) return 'Details show in the app.';
  const v1 = module.actions.filter((a) => a.release === 'v1').length;
  const later = module.actions.length - v1;
  const what =
    module.actions.length === 0
      ? 'Adds a screen or a service, no task actions'
      : `${v1} task action${v1 === 1 ? '' : 's'}${later ? `, ${later} more in v1.1` : ''}`;
  return what + notBuiltYet(module.phase);
}
