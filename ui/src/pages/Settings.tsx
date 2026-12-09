import { disable, enable, isEnabled } from '@tauri-apps/plugin-autostart';
import { AppWindow, Archive, ArchiveRestore, Bell, Bug, Database, FolderLock, History, Info, Keyboard, Power, RefreshCw, RotateCcw, ShieldCheck, Trash2, X } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';

import { KeyRecorder } from '@/components/KeyRecorder';
import { Keys } from '@/components/Keys';
import { Group, Page, PageHeader, Row } from '@/components/Layout';
import { RestoreDialog } from '@/components/RestoreDialog';
import { Button } from '@/components/ui/button';
import { Input, Select } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';
import { api, errorText } from '@/lib/api';
import { useModules } from '@/lib/modules';
import { useNav } from '@/lib/nav';
import { iconFor } from '@/lib/owners';
import { getAppInfo, inApp, type AppInfo } from '@/lib/tauri';
import { when } from '@/lib/format';
import type { AppLists, BackupView, GeneralSettings, OwnFiles, ShortcutView, UpdateView } from '@/lib/types';
import { isBuilt } from '@/modules';

export function Settings() {
  const { isOn } = useModules();
  // Bumped after a restore, so every section reads its settings again.
  const [generation, setGeneration] = useState(0);
  const general = useGeneral(generation);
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
        <GeneralRows key={generation} cleaning={isOn('cleaning')} general={general} />
      </Group>

      <div key={generation} className="contents">
        {isOn('shortcuts') && <Shortcuts />}

        <NeverTouch />

        {isOn('power') && <CloseLists />}
      </div>

      <Modules />

      <BackUp onRestored={() => setGeneration((n) => n + 1)} />

      <Group title="About">
        <Updates key={generation} version={info?.version ?? null} general={general} />
        <Diagnostics />
        <Row
          icon={Database}
          title="Data"
          description={
            <span className="flex flex-col">
              <span data-selectable className="font-mono text-code break-all">
                {info?.dataFolder ?? (inApp ? '…' : 'Shown in the app')}
              </span>
              <span>One database file, handyman.db, and the app's log beside it. Your tasks and settings stay on this PC.</span>
            </span>
          }
        />
      </Group>
    </Page>
  );
}

const KEEP_FOR: { days: number | null; label: string }[] = [
  { days: 90, label: '90 days' },
  { days: 365, label: '1 year' },
  { days: null, label: 'Always' },
];

type GeneralState = ReturnType<typeof useGeneral>;

/** The general settings, kept in one place for every section that changes them. */
function useGeneral(generation: number) {
  const [general, setGeneral] = useState<GeneralSettings | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    api.general.get().then(setGeneral, (error) => setProblem(errorText(error)));
  }, [generation]);

  const change = useCallback(
    async (patch: Partial<GeneralSettings>) => {
      if (!general) return;
      setProblem(null);
      try {
        setGeneral(await api.general.set({ ...general, ...patch }));
      } catch (error) {
        setProblem(errorText(error));
      }
    },
    [general],
  );

  return { general, change, problem };
}

/** Notifications, how long Activity keeps runs, and what happens to the user's own files. */
function GeneralRows({ cleaning, general: shared }: { cleaning: boolean; general: GeneralState }) {
  const { general } = shared;
  const [ownFiles, setOwnFiles] = useState<OwnFiles | null>(null);
  const [ownProblem, setProblem] = useState<string | null>(null);
  const problem = shared.problem ?? ownProblem;

  useEffect(() => {
    api.ownFiles.get().then(setOwnFiles, (error) => setProblem(errorText(error)));
  }, []);

  async function change<T>(work: Promise<T>, done: (value: T) => void) {
    setProblem(null);
    try {
      done(await work);
    } catch (error) {
      setProblem(errorText(error));
    }
  }

  // A number saved outside these choices, such as 30 days, still shows.
  const keepFor =
    general && !KEEP_FOR.some((option) => option.days === general.activityDays)
      ? [...KEEP_FOR, { days: general.activityDays, label: `${general.activityDays} days` }]
      : KEEP_FOR;

  return (
    <>
      <Row
        icon={Bell}
        title="Notifications"
        description={problem ?? "A short note when a task finishes. Windows' Do not disturb holds them back either way."}
      >
        <Select
          aria-label="Notifications"
          disabled={!general}
          value={general?.quiet ? 'quiet' : 'all'}
          onChange={(event) => void shared.change({ quiet: event.target.value === 'quiet' })}
        >
          <option value="all">After every run</option>
          <option value="quiet">Only when something needs me</option>
        </Select>
      </Row>
      <Row icon={History} title="Keep Activity for" description="Older runs are forgotten. Undo works for 30 days whatever you pick.">
        <Select
          aria-label="Keep Activity for"
          disabled={!general}
          value={String(general?.activityDays ?? 'always')}
          onChange={(event) => {
            const days = event.target.value === 'always' ? null : Number(event.target.value);
            void shared.change({ activityDays: days });
          }}
        >
          {keepFor.map((option) => (
            <option key={option.label} value={String(option.days ?? 'always')}>
              {option.label}
            </option>
          ))}
        </Select>
      </Row>
      {cleaning && (
        <Row
          icon={Trash2}
          title="Your own files"
          description={
            ownFiles === 'deleteForever'
              ? "Old screenshots and Downloads are deleted for good when a task clears them. There's no undo."
              : 'Old screenshots and Downloads go to the Recycle Bin when a task clears them. Temp files are always deleted for good.'
          }
        >
          <Select
            aria-label="What happens to your own files"
            disabled={!ownFiles}
            value={ownFiles ?? 'recycleBin'}
            onChange={(event) => void change(api.ownFiles.set(event.target.value as OwnFiles), setOwnFiles)}
          >
            <option value="recycleBin">Send to the Recycle Bin</option>
            <option value="deleteForever">Delete for good</option>
          </Select>
        </Row>
      )}
    </>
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

  const setDontAsk = (taskId: number, dontAsk: boolean) => {
    setProblem(null);
    api.shortcuts.setDontAsk(taskId, dontAsk).then(load, (error) => setProblem(errorText(error)));
  };

  const own = (list ?? []).filter((item) => item.taskId === null);
  const tasks = (list ?? []).filter((item) => item.taskId !== null);

  return (
    <Group
      title="Keyboard shortcuts"
      description="They work anywhere in Windows, with this window closed. Change a task's keys in the task. Turning off Ask first lets the keys shut down or close apps at once. It turns back on when the keys or those steps change."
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
            item.problem ? (
              <span className="text-danger-text">{item.problem}</span>
            ) : !item.on ? (
              'The task is off'
            ) : item.dontAsk === null ? (
              'Runs the task'
            ) : item.dontAsk ? (
              'Runs the task at once, without asking'
            ) : (
              'Asks in the confirmation box first'
            )
          }
          onClick={() => go({ page: 'task', taskId: item.taskId })}
        >
          {item.keys && <Keys keys={item.keys} className={item.on ? undefined : 'opacity-50'} />}
          {item.dontAsk !== null && item.taskId !== null && (
            <span className="ml-2 flex items-center gap-3">
              <span className="text-soft">Ask first</span>
              <Switch
                label={`Ask before ${item.name} runs from its keys`}
                checked={!item.dontAsk}
                onCheckedChange={(ask) => setDontAsk(item.taskId!, !ask)}
              />
            </span>
          )}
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

/** Back up every task and setting as one file, or restore one. */
function BackUp({ onRestored }: { onRestored: () => void }) {
  const { reload } = useModules();
  const [opened, setOpened] = useState<BackupView | null>(null);
  const [said, setSaid] = useState<{ backUp?: string; restore?: string }>({});
  const [problem, setProblem] = useState<string | null>(null);
  const [working, setWorking] = useState(false);

  async function backUp() {
    setProblem(null);
    setWorking(true);
    try {
      const saved = await api.files.backUp();
      if (saved) {
        const left = saved.unreadable ? ` ${saved.unreadable} that couldn't be read ${saved.unreadable === 1 ? 'is' : 'are'} left out.` : '';
        setSaid({ backUp: `Saved ${saved.tasks} ${saved.tasks === 1 ? 'task' : 'tasks'} and your settings in ${saved.path}.${left}` });
      }
    } catch (error) {
      setProblem(errorText(error));
    } finally {
      setWorking(false);
    }
  }

  async function open() {
    setProblem(null);
    try {
      setOpened(await api.files.openBackup());
    } catch (error) {
      setProblem(errorText(error));
    }
  }

  return (
    <Group title="Back up and restore" description="Every task and setting as one file, to keep somewhere safe or to set up another PC.">
      <Row
        icon={Archive}
        title="Back up"
        description={
          said.backUp ? (
            <span data-selectable className="[overflow-wrap:anywhere]">{said.backUp}</span>
          ) : (
            'Your tasks, the Never touch list, shortcuts and the other settings here. Activity stays out.'
          )
        }
      >
        <Button disabled={working} onClick={() => void backUp()}>
          Back up…
        </Button>
      </Row>
      <Row
        icon={ArchiveRestore}
        title="Restore"
        description={
          said.restore ? (
            <span data-selectable className="[overflow-wrap:anywhere]">{said.restore}</span>
          ) : (
            "Replaces your tasks and settings with a backup's, after showing what it brings. What you have now is saved first."
          )
        }
      >
        <Button onClick={() => void open()}>Restore…</Button>
      </Row>
      {problem && <p className="m-0 px-4 py-3 text-caption text-danger-text">{problem}</p>}
      {opened && (
        <RestoreDialog
          view={opened}
          onClose={() => setOpened(null)}
          onDone={(restored) => {
            setOpened(null);
            setSaid({
              restore: `Restored ${restored.tasks} ${restored.tasks === 1 ? 'task' : 'tasks'} and the settings. What you had is saved in ${restored.keptAt}.`,
            });
            void reload();
            onRestored();
          }}
        />
      )}
    </Group>
  );
}

/** The version, the Check for updates button, and the daily check. */
function Updates({ version, general: shared }: { version: string | null; general: GeneralState }) {
  const { general } = shared;
  const [lastChecked, setLastChecked] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);
  const [found, setFound] = useState<UpdateView | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    api.updates.state().then((state) => setLastChecked(state.lastChecked), () => undefined);
  }, []);

  async function check() {
    setChecking(true);
    setProblem(null);
    try {
      const view = await api.updates.check();
      setFound(view);
      setLastChecked(view.checkedAt);
    } catch (error) {
      setProblem(errorText(error));
    } finally {
      setChecking(false);
    }
  }


  const status = checking ? (
    'Asking GitHub…'
  ) : problem ? (
    <span className="text-danger-text">{problem}</span>
  ) : found?.newer ? (
    <span className="text-action-text">Version {found.latest.version} is out. Download the installer from its page and run it; your tasks stay.</span>
  ) : found ? (
    'You have the newest version.'
  ) : lastChecked ? (
    `Last checked ${when(lastChecked).replace(/^[A-Z]/, (c) => c.toLowerCase())}.`
  ) : (
    'Chores for your PC, done in the background.'
  );

  return (
    <>
      <Row icon={Info} title={version ? `Handyman ${version}` : inApp ? 'Handyman' : 'Handyman (browser preview)'} description={status}>
        {found?.newer ? (
          <Button variant="main" onClick={() => void api.updates.open(found.latest.page).catch((error) => setProblem(errorText(error)))}>
            Open the download page
          </Button>
        ) : (
          <Button disabled={checking} onClick={() => void check()}>
            Check for updates
          </Button>
        )}
      </Row>
      <Row
        icon={RefreshCw}
        title="Check for updates every day"
        description="Asks GitHub once a day and tells you with a notification when a new version is out. Only the version is asked for."
      >
        <Switch
          label="Check for updates every day"
          checked={general?.checkForUpdates ?? false}
          disabled={!general}
          onCheckedChange={(on) => void shared.change({ checkForUpdates: on })}
          showState
        />
      </Row>
    </>
  );
}

/** Saves the diagnostics text file for a bug report. */
function Diagnostics() {
  const [saved, setSaved] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  async function save() {
    setProblem(null);
    try {
      const path = await api.files.saveDiagnostics();
      if (path) setSaved(path);
    } catch (error) {
      setProblem(errorText(error));
    }
  }

  return (
    <Row
      icon={Bug}
      title="Export diagnostics"
      description={
        problem ? (
          <span className="text-danger-text">{problem}</span>
        ) : saved ? (
          <span data-selectable className="[overflow-wrap:anywhere]">
            Saved in {saved}. Read it before you share it.
          </span>
        ) : (
          "A text file for a bug report: the version, Windows' version, how Handyman is set up, recent runs and the app's log. It names your tasks and can name folders, so read it before you share it."
        )
      }
    >
      <Button onClick={() => void save()}>Export…</Button>
    </Row>
  );
}
