import { disable, enable, isEnabled } from '@tauri-apps/plugin-autostart';
import { Database, FolderLock, Info, Power, X } from 'lucide-react';
import { useEffect, useState } from 'react';

import { Group, Page, PageHeader, Row } from '@/components/Layout';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';
import { api, errorText } from '@/lib/api';
import { useModules } from '@/lib/modules';
import { iconFor } from '@/lib/owners';
import { getAppInfo, inApp, type AppInfo } from '@/lib/tauri';
import { isBuilt } from '@/modules';

export function Settings() {
  const [startWithWindows, setStartWithWindows] = useState(false);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    if (!inApp) return;
    isEnabled().then(setStartWithWindows, (err: unknown) => setProblem(String(err)));
    getAppInfo().then(setInfo, () => undefined);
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
    <Page>
      <PageHeader title="Settings" />

      <Group title="General">
        <Row
          icon={Power}
          title="Start Handyman when Windows starts"
          description={problem ?? 'It starts quietly in the tray, so tasks run without opening this window.'}
        >
          <Switch
            label="Start Handyman when Windows starts"
            checked={startWithWindows}
            disabled={!inApp}
            onCheckedChange={(on) => void changeStartWithWindows(on)}
            showState
          />
        </Row>
      </Group>

      <NeverTouch />

      <Modules />

      <Group title="About">
        <Row icon={Info} title="Handyman" description="Chores for your PC, done in the background.">
          <span className="text-soft tabular-nums">{info ? `Version ${info.version}` : inApp ? '…' : 'Browser preview'}</span>
        </Row>
        <Row
          icon={Database}
          title="Data"
          description={
            <span className="flex flex-col">
              <span data-selectable className="font-mono text-code break-all">
                {info?.dataFolder ?? (inApp ? '…' : 'Shown in the app')}
              </span>
              <span>One database file, handyman.db. Nothing leaves this PC.</span>
            </span>
          }
        />
      </Group>
    </Page>
  );
}

/** Folders and files Handyman never deletes or moves, on top of Windows' own folders. */
function NeverTouch() {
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
    <Group
      title="Never touch"
      description="No task deletes or moves anything here, or inside a folder here. Windows, Program Files and your user folder itself are always safe."
    >
      {list?.map((item) => (
        <Row
          key={item}
          icon={FolderLock}
          title={
            <span data-selectable className="font-mono text-code break-all">
              {item}
            </span>
          }
        >
          <Button size="sm" variant="quiet" aria-label={`Take ${item} off the list`} onClick={() => void change(api.neverTouch.remove(item))}>
            <X /> Remove
          </Button>
        </Row>
      ))}
      <form
        className="flex items-center gap-3 px-4 py-3"
        onSubmit={(event) => {
          event.preventDefault();
          if (path.trim()) void change(api.neverTouch.add(path.trim()));
        }}
      >
        <Input
          className="flex-1 font-mono text-code"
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
    </Group>
  );
}

/** Every built module with a switch. Turning one off hides its screens and pauses tasks that use it. */
function Modules() {
  const { modules, setOn, problem } = useModules();
  const shown = modules.filter((module) => isBuilt(module.phase));

  return (
    <Group title="Modules" description="Turn off what you don't need. Its screens hide, and tasks that use it pause until it's back on.">
      {shown.map((module) => (
        <Row key={module.id} icon={iconFor(module.id)} title={module.name} description={module.summary}>
          <Switch label={module.name} checked={module.on} onCheckedChange={(on) => void setOn(module.id, on)} showState />
        </Row>
      ))}
      {problem && <p className="m-0 px-4 py-3 text-caption text-danger-text">{problem}</p>}
    </Group>
  );
}
