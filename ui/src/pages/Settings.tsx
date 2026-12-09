import { disable, enable, isEnabled } from '@tauri-apps/plugin-autostart';
import { AppWindow, Database, FolderLock, Info, Keyboard, Power, RotateCcw, ShieldCheck, X } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';

import { KeyRecorder } from '@/components/KeyRecorder';
import { Keys } from '@/components/Keys';
import { Group, Page, PageHeader, Row } from '@/components/Layout';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';
import { api, errorText } from '@/lib/api';
import { useModules } from '@/lib/modules';
import { useNav } from '@/lib/nav';
import { iconFor } from '@/lib/owners';
import { getAppInfo, inApp, type AppInfo } from '@/lib/tauri';
import type { AppLists, ShortcutView } from '@/lib/types';
import { isBuilt } from '@/modules';

export function Settings() {
  const { isOn } = useModules();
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

      {isOn('shortcuts') && <Shortcuts />}

      <NeverTouch />

      {isOn('power') && <CloseLists />}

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

/** Every keyboard shortcut: Handyman's own, which can be changed here, then each task's. */
function Shortcuts() {
  const { go } = useNav();
  const [list, setList] = useState<ShortcutView[] | null>(null);
  const [editing, setEditing] = useState<{ id: string; keys: string } | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  const load = useCallback(() => {
    api.shortcuts.list().then(setList, (error) => setProblem(errorText(error)));
  }, []);
  useEffect(load, [load]);

  const set = (id: string, keys: string | null) => {
    setProblem(null);
    api.shortcuts.set(id, keys).then(
      () => {
        setEditing(null);
        load();
      },
      (error) => setProblem(errorText(error)),
    );
  };

  const own = (list ?? []).filter((item) => item.taskId === null);
  const tasks = (list ?? []).filter((item) => item.taskId !== null);

  return (
    <Group
      title="Keyboard shortcuts"
      description="They work anywhere in Windows, with this window closed. Change a task's keys in the task."
    >
      {own.map((item) => {
        const open = editing?.id === item.id;
        return (
          <Row
            key={item.id}
            icon={Keyboard}
            title={item.name}
            description={
              item.problem ? (
                <span className="text-danger-text">{item.problem}</span>
              ) : item.keys === null ? (
                'Off'
              ) : undefined
            }
            below={
              open && (
                <div className="flex flex-col gap-3">
                  <KeyRecorder keys={editing.keys} onChange={(keys) => setEditing({ id: item.id, keys })} />
                  <div className="flex gap-2">
                    <Button size="sm" variant="main" onClick={() => set(item.id, editing.keys.trim() || null)}>
                      Save
                    </Button>
                    <Button size="sm" variant="quiet" onClick={() => setEditing(null)}>
                      Cancel
                    </Button>
                  </div>
                </div>
              )
            }
          >
            {item.keys && !open && <Keys keys={item.keys} />}
            {!open && (
              <Button size="sm" onClick={() => setEditing({ id: item.id, keys: item.keys ?? item.usual ?? '' })}>
                {item.keys ? 'Change' : 'Turn on'}
              </Button>
            )}
            {!open && item.usual && item.keys !== item.usual && (
              <Button size="sm" variant="quiet" aria-label={`Put ${item.name} back to ${item.usual}`} onClick={() => set(item.id, item.usual)}>
                <RotateCcw /> Usual keys
              </Button>
            )}
          </Row>
        );
      })}
      {tasks.map((item) => (
        <Row
          key={item.id}
          icon={Keyboard}
          title={item.name}
          description={
            item.problem ? <span className="text-danger-text">{item.problem}</span> : item.on ? 'Runs the task' : 'The task is off'
          }
          onClick={() => go({ page: 'task', taskId: item.taskId })}
        >
          {item.keys && <Keys keys={item.keys} className={item.on ? undefined : 'opacity-50'} />}
        </Row>
      ))}
      {problem && <p className="m-0 px-4 py-3 text-caption text-danger-text">{problem}</p>}
    </Group>
  );
}

/** Close everything's two lists: programs it never closes, and more it always closes. */
function CloseLists() {
  const [lists, setLists] = useState<AppLists | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    api.appLists.get().then(setLists, (error) => setProblem(errorText(error)));
  }, []);

  const save = (next: AppLists) => {
    setProblem(null);
    api.appLists.set(next).then(setLists, (error) => setProblem(errorText(error)));
  };

  if (!lists) return problem ? <p className="m-0 text-danger-text">{problem}</p> : null;

  return (
    <>
      <ProgramList
        title="Never close"
        description="Close everything and Free up memory leave these running. Explorer and Windows' own programs are always left."
        icon={ShieldCheck}
        items={lists.neverClose}
        onChange={(neverClose) => save({ ...lists, neverClose })}
        problem={problem}
      />
      <ProgramList
        title="Also close"
        description="Close everything closes these too, even without a window, such as chat apps that hide in the tray."
        icon={AppWindow}
        items={lists.alsoClose}
        onChange={(alsoClose) => save({ ...lists, alsoClose })}
        problem={null}
      />
    </>
  );
}

function ProgramList({
  title,
  description,
  icon,
  items,
  onChange,
  problem,
}: {
  title: string;
  description: string;
  icon: typeof ShieldCheck;
  items: string[];
  onChange: (items: string[]) => void;
  problem: string | null;
}) {
  const [name, setName] = useState('');
  const add = () => {
    let program = name.trim().toLowerCase();
    if (!program) return;
    if (!program.endsWith('.exe')) program += '.exe';
    if (!items.includes(program)) onChange([...items, program]);
    setName('');
  };
  return (
    <Group title={title} description={description}>
      {items.map((item) => (
        <Row key={item} icon={icon} title={<span className="font-mono text-code">{item}</span>}>
          <Button size="sm" variant="quiet" aria-label={`Take ${item} off the list`} onClick={() => onChange(items.filter((other) => other !== item))}>
            <X /> Remove
          </Button>
        </Row>
      ))}
      <form
        className="flex items-center gap-3 px-4 py-3"
        onSubmit={(event) => {
          event.preventDefault();
          add();
        }}
      >
        <Input
          className="flex-1 font-mono text-code"
          placeholder="slack.exe"
          aria-label={`Program to add to ${title}`}
          value={name}
          onChange={(event) => setName(event.target.value)}
        />
        <Button type="submit" disabled={!name.trim()}>
          Add
        </Button>
      </form>
      {problem && <p className="m-0 px-4 pb-3 text-caption text-danger-text">{problem}</p>}
    </Group>
  );
}
