import {
  CircleCheck,
  Copy,
  ExternalLink,
  FileKey,
  GitBranch,
  KeyRound,
  LoaderCircle,
  Plus,
  Server,
  ShieldCheck,
  Terminal,
  TriangleAlert,
} from 'lucide-react';
import { useCallback, useEffect, useState, type ReactNode } from 'react';

import { Dialog } from '@/components/Dialog';
import { Group, Page, PageHeader, Row } from '@/components/Layout';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { api, errorText } from '@/lib/api';
import type { SshOverview, SshServer, SshServerForm, SshTest } from '@/lib/types';

/** What a test said, by the name it tested ("github.com" or a server's). */
type Result = SshTest | 'testing';
type Results = Record<string, Result>;
type Trusting = { name: string; test: Extract<SshTest, { result: 'needsTrust' }> };

/**
 * SSH: the GitHub key and the servers, set up in Windows' own SSH. Afterwards
 * `ssh <name>` works in any terminal.
 */
export function SshPage() {
  const [view, setView] = useState<SshOverview | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [results, setResults] = useState<Results>({});
  const [trusting, setTrusting] = useState<Trusting | null>(null);

  const load = useCallback(() => {
    api.ssh.overview().then(setView, (error) => setProblem(errorText(error)));
  }, []);
  useEffect(load, [load]);

  const show = (name: string, result: Result | null) =>
    setResults((current) => {
      const next = { ...current };
      if (result) next[name] = result;
      else delete next[name];
      return next;
    });

  const test = useCallback(async (name: string) => {
    show(name, 'testing');
    try {
      const result = await api.ssh.test(name);
      if (result.result === 'needsTrust') {
        show(name, null);
        setTrusting({ name, test: result });
      } else show(name, result);
    } catch (error) {
      show(name, { result: 'failed', message: errorText(error) });
    }
  }, []);

  const trust = async () => {
    if (!trusting) return;
    const { name, test: seen } = trusting;
    setTrusting(null);
    show(name, 'testing');
    try {
      show(name, await api.ssh.trust(name, seen.fingerprints));
    } catch (error) {
      show(name, { result: 'failed', message: errorText(error) });
    }
  };

  return (
    <Page>
      <PageHeader
        title="SSH"
        description={
          <>
            Your GitHub key and your servers, set up in Windows' own SSH. Afterwards{' '}
            <code className="font-mono text-code text-ink">ssh &lt;name&gt;</code> works in any terminal.
          </>
        }
      />

      {problem && <p className="m-0 text-danger-text">{problem}</p>}
      {view === null && !problem && <p className="m-0 text-muted">Looking at your SSH settings…</p>}

      {view && !view.tools.openssh && (
        <Card className="flex items-start gap-3 p-4">
          <TriangleAlert className="mt-0.5 size-5 shrink-0 text-warn" strokeWidth={1.5} aria-hidden />
          <div className="flex flex-col gap-1">
            <span className="text-ink">Windows' OpenSSH client isn't installed</span>
            <span className="text-soft">Add it in Settings, Apps, Optional features: search for OpenSSH Client. Then come back here.</span>
          </div>
        </Card>
      )}

      {view?.tools.openssh && (
        <>
          <GithubKey view={view} result={results['github.com']} onTest={() => void test('github.com')} onChanged={load} />
          <Servers view={view} results={results} onTest={(name) => void test(name)} onChanged={load} />
          <ThisPc view={view} onChanged={load} />
        </>
      )}

      {trusting && <TrustDialog trusting={trusting} onTrust={() => void trust()} onClose={() => setTrusting(null)} />}
    </Page>
  );
}

/** A test's outcome as one line. */
function TestLine({ result }: { result: Result }) {
  if (result === 'testing')
    return (
      <span className="flex items-center gap-1.5 text-caption text-soft" aria-live="polite">
        <LoaderCircle className="size-3.5 animate-spin" aria-hidden /> Connecting…
      </span>
    );
  if (result.result === 'connected')
    return (
      <span className="flex items-center gap-1.5 text-caption text-action-text" aria-live="polite">
        <CircleCheck className="size-3.5" aria-hidden />
        {result.account ? `Connected as ${result.account}` : 'Connected'}
      </span>
    );
  if (result.result === 'failed')
    return (
      <span className="flex items-start gap-1.5 text-caption text-danger-text" aria-live="polite">
        <TriangleAlert className="mt-px size-3.5 shrink-0" aria-hidden /> {result.message}
      </span>
    );
  return null;
}

function GithubKey({
  view,
  result,
  onTest,
  onChanged,
}: {
  view: SshOverview;
  result: Result | undefined;
  onTest: () => void;
  onChanged: () => void;
}) {
  const [copied, setCopied] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const key = view.github.key;
  const fail = (error: unknown) => setProblem(errorText(error));

  if (view.github.theirs) {
    return (
      <Group title="GitHub">
        <Row
          icon={KeyRound}
          title="Your SSH config has its own github.com entry"
          description={result ? <TestLine result={result} /> : 'Handyman leaves it as it is.'}
        >
          <Button size="sm" disabled={result === 'testing'} onClick={onTest}>
            Test
          </Button>
        </Row>
      </Group>
    );
  }

  if (!key) return <GithubSetup existing={view.github.existing} onDone={onChanged} />;

  const copy = () => {
    setProblem(null);
    api.ssh.copyPublicKey().then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    }, fail);
  };

  return (
    <section className="flex flex-col gap-2">
      <div className="flex flex-col">
        <h2 className="m-0 text-body font-semibold">GitHub</h2>
        <p className="m-0 text-caption text-muted">Push and pull with this key instead of a password</p>
      </div>
      <Card className="grid grid-cols-1 gap-8 p-6 min-[900px]:grid-cols-[auto_minmax(0,1fr)]">
        <figure className="m-0 flex flex-col items-center gap-2 self-start">
          <pre
            className="m-0 rounded-[var(--radius-control)] border border-line bg-page px-4 py-3 font-mono text-[12px] leading-4 text-soft"
            aria-label="The key's picture, as ssh-keygen draws it"
          >
            {key.art || 'No picture'}
          </pre>
          <figcaption className="text-caption text-muted">Its picture, as ssh-keygen draws it</figcaption>
        </figure>
        <div className="flex min-w-0 flex-col gap-4">
          <div className="flex min-w-0 flex-col gap-1">
            <span className="text-caption text-muted">Fingerprint</span>
            <span data-selectable className="font-mono text-code break-all text-ink">
              {key.fingerprint}
            </span>
            <span data-selectable className="truncate font-mono text-caption text-muted" title={key.path}>
              {key.path}
            </span>
          </div>
          <ol className="m-0 flex list-none flex-col p-0">
            <Step number={1} text="Copy the public key">
              <Button size="sm" onClick={copy}>
                <Copy /> {copied ? 'Copied' : 'Copy'}
              </Button>
            </Step>
            <Step number={2} text="Paste it on GitHub's New SSH key page, and save">
              <Button size="sm" onClick={() => api.ssh.openGithub().catch(fail)}>
                <ExternalLink /> Open GitHub
              </Button>
            </Step>
            <Step number={3} text="Test the connection" status={result && <TestLine result={result} />}>
              <Button size="sm" variant="main" disabled={result === 'testing'} onClick={onTest}>
                Test
              </Button>
            </Step>
          </ol>
          {problem && <p className="m-0 text-caption text-danger-text">{problem}</p>}
        </div>
      </Card>
    </section>
  );
}

function Step({ number, text, status, children }: { number: number; text: string; status?: ReactNode; children: ReactNode }) {
  return (
    <li className="flex min-h-12 items-center gap-3 border-b border-line py-2 last:border-b-0">
      <span className="grid size-6 shrink-0 place-items-center rounded-full border border-field font-mono text-caption text-soft tabular-nums">
        {number}
      </span>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="text-ink">{text}</span>
        {status}
      </span>
      {children}
    </li>
  );
}

/** No GitHub key yet: make one, or use a key already in .ssh. */
function GithubSetup({ existing, onDone }: { existing: string[]; onDone: () => void }) {
  const [email, setEmail] = useState('');
  const [passphrase, setPassphrase] = useState('');
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const run = (work: Promise<unknown>) => {
    setBusy(true);
    setProblem(null);
    work.then(onDone, (error) => setProblem(errorText(error))).finally(() => setBusy(false));
  };

  return (
    <Group
      title="GitHub"
      description="Push and pull with a key instead of a password. Handyman makes the key, adds it to your SSH settings, and tests it."
    >
      <form
        className="flex flex-col gap-4 p-4"
        onSubmit={(event) => {
          event.preventDefault();
          run(api.ssh.githubCreate(email, passphrase));
        }}
      >
        <div className="grid grid-cols-1 gap-4 min-[900px]:grid-cols-2">
          <Field label="Email of your GitHub account">
            <Input type="email" value={email} onChange={(event) => setEmail(event.target.value)} placeholder="you@example.com" />
          </Field>
          <Field label="Passphrase (optional)">
            <Input type="password" value={passphrase} onChange={(event) => setPassphrase(event.target.value)} autoComplete="new-password" />
          </Field>
        </div>
        <p className="m-0 text-caption text-muted">
          An Ed25519 key in .ssh\id_ed25519_github. It never leaves this PC. With a passphrase, turn on the SSH agent below so
          it's asked once, not every time.
        </p>
        <div className="flex items-center gap-3">
          <Button type="submit" variant="main" disabled={busy || !email.trim()}>
            {busy && <LoaderCircle className="animate-spin" />} Make the key
          </Button>
          {problem && <span className="text-caption text-danger-text">{problem}</span>}
        </div>
      </form>
      {existing.map((path) => (
        <Row key={path} icon={KeyRound} title="Use a key you already have" description={<span className="font-mono text-code">{path}</span>}>
          <Button size="sm" disabled={busy} onClick={() => run(api.ssh.githubUse(path))}>
            Use this key
          </Button>
        </Row>
      ))}
    </Group>
  );
}

const EMPTY: SshServerForm = { name: '', hostName: '', user: 'ubuntu', port: 22, pem: '', copy: true };

function Servers({
  view,
  results,
  onTest,
  onChanged,
}: {
  view: SshOverview;
  results: Results;
  onTest: (name: string) => void;
  onChanged: () => void;
}) {
  const [editing, setEditing] = useState<{ form: SshServerForm; original: string | null } | null>(null);
  const [removing, setRemoving] = useState<SshServer | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  const add = () => setEditing({ form: EMPTY, original: null });
  const edit = (server: SshServer) =>
    setEditing({
      original: server.name,
      form: {
        name: server.name,
        hostName: server.hostName,
        user: server.user,
        port: server.port,
        pem: server.identityFile,
        copy: server.identityFile.startsWith('~/.ssh/keys/'),
      },
    });

  return (
    <section className="flex flex-col gap-2">
      <div className="flex items-end gap-4">
        <div className="flex min-w-0 flex-1 flex-col">
          <h2 className="m-0 text-body font-semibold">Servers</h2>
          <p className="m-0 text-caption text-muted">From a .pem file, such as one from AWS. Each gets a short name to ssh to</p>
        </div>
        {!editing && (
          <Button onClick={add}>
            <Plus /> Add server
          </Button>
        )}
      </div>

      {editing && (
        <ServerEditor
          initial={editing.form}
          original={editing.original}
          onCancel={() => setEditing(null)}
          onSaved={(name) => {
            setEditing(null);
            onChanged();
            onTest(name);
          }}
        />
      )}

      {(view.servers.length > 0 || !editing) && (
        <Card className="overflow-hidden">
          {view.servers.length === 0 && (
            <Row icon={Plus} title="Add a server" description="Give it a short name, its IP and user, and its .pem file." onClick={add} />
          )}
          {view.servers.map((server) => {
            const result = results[server.name];
            return (
              <Row
                key={server.name}
                icon={Server}
                title={<span className="font-mono text-code">{server.name}</span>}
                description={
                  <span className="flex flex-col gap-0.5">
                    <span className="tabular-nums">
                      {server.user}@{server.hostName}
                      {server.port !== 22 && ` · port ${server.port}`}
                    </span>
                    {!server.keyFound && (
                      <span className="flex items-center gap-1.5 text-warn">
                        <TriangleAlert className="size-3.5" aria-hidden /> The key file isn't at {server.identityFile}
                      </span>
                    )}
                    {result && <TestLine result={result} />}
                  </span>
                }
              >
                <Button size="sm" variant="quiet" disabled={result === 'testing'} onClick={() => onTest(server.name)}>
                  Test
                </Button>
                <Button size="sm" variant="quiet" onClick={() => edit(server)}>
                  Edit
                </Button>
                <Button size="sm" variant="quiet" onClick={() => setRemoving(server)}>
                  Remove
                </Button>
                <Button size="sm" onClick={() => api.ssh.openTerminal(server.name).catch((error) => setProblem(errorText(error)))}>
                  <Terminal /> Connect
                </Button>
              </Row>
            );
          })}
          {problem && <p className="m-0 px-4 py-3 text-caption text-danger-text">{problem}</p>}
        </Card>
      )}

      {removing && (
        <RemoveDialog
          server={removing}
          onClose={() => setRemoving(null)}
          onRemoved={() => {
            setRemoving(null);
            onChanged();
          }}
        />
      )}
    </section>
  );
}

/** Adding or changing a server, beside the lines it writes into the SSH config. */
function ServerEditor({
  initial,
  original,
  onCancel,
  onSaved,
}: {
  initial: SshServerForm;
  original: string | null;
  onCancel: () => void;
  onSaved: (name: string) => void;
}) {
  const [form, setForm] = useState(initial);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const set = <K extends keyof SshServerForm>(key: K, value: SshServerForm[K]) => setForm((current) => ({ ...current, [key]: value }));

  const name = form.name.trim() || 'name';
  const keyLine = form.copy ? `~/.ssh/keys/${name}.pem` : form.pem.trim().replaceAll('\\', '/') || 'the .pem file';
  const lines = [
    `# Handyman: ${name}`,
    `Host ${name}`,
    `  HostName ${form.hostName.trim() || 'IP or host name'}`,
    `  User ${form.user.trim() || 'user'}`,
    `  Port ${form.port || 22}`,
    `  IdentityFile ${keyLine.includes(' ') ? `"${keyLine}"` : keyLine}`,
    '  IdentitiesOnly yes',
    `# End Handyman: ${name}`,
  ].join('\n');

  const save = () => {
    setBusy(true);
    setProblem(null);
    const sent = { ...form, name: form.name.trim(), pem: form.pem.trim() };
    api.ssh.save(sent, original).then(
      () => onSaved(sent.name),
      (error) => {
        setProblem(errorText(error));
        setBusy(false);
      },
    );
  };

  return (
    <Card className="grid grid-cols-1 gap-8 p-6 min-[1000px]:grid-cols-2">
      <form
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          save();
        }}
      >
        <h3 className="m-0 text-body font-semibold">{original ? `Change ${original}` : 'Add a server'}</h3>
        <Field label="Short name" hint="What you type after ssh">
          <Input autoFocus className="font-mono text-code" placeholder="prod-api" value={form.name} onChange={(event) => set('name', event.target.value)} />
        </Field>
        <div className="grid grid-cols-[minmax(0,1fr)_96px] gap-3">
          <Field label="IP or host name">
            <Input className="font-mono text-code" placeholder="203.0.113.10" value={form.hostName} onChange={(event) => set('hostName', event.target.value)} />
          </Field>
          <Field label="Port">
            <Input
              type="number"
              min={1}
              max={65535}
              className="tabular-nums"
              value={form.port}
              onChange={(event) => set('port', Number(event.target.value) || 0)}
            />
          </Field>
        </div>
        <Field label="User" hint="ubuntu on Ubuntu, ec2-user on Amazon Linux">
          <Input className="font-mono text-code" value={form.user} onChange={(event) => set('user', event.target.value)} />
        </Field>
        <div className="flex flex-col gap-1">
          <label htmlFor="ssh-pem" className="text-caption text-soft">
            Key file (.pem)
          </label>
          <div className="flex gap-2">
            <Input
              id="ssh-pem"
              className="min-w-0 flex-1 font-mono text-code"
              placeholder="C:\Users\you\Downloads\prod.pem"
              value={form.pem}
              onChange={(event) => set('pem', event.target.value)}
            />
            <Button onClick={() => api.ssh.pickPem().then((path) => path && set('pem', path), (error) => setProblem(errorText(error)))}>
              <FileKey /> Browse
            </Button>
          </div>
        </div>
        <Checkbox checked={form.copy} onCheckedChange={(on) => set('copy', on)} className="items-start">
          <span className="flex flex-col">
            <span className="text-ink">Copy it into .ssh\keys</span>
            <span className="text-caption text-muted">So it keeps working if the original is moved or deleted</span>
          </span>
        </Checkbox>
        <div className="flex items-center gap-2">
          <Button type="submit" variant="main" disabled={busy}>
            {busy && <LoaderCircle className="animate-spin" />} Save and test
          </Button>
          <Button variant="quiet" onClick={onCancel}>
            Cancel
          </Button>
        </div>
        {problem && <p className="m-0 text-caption text-danger-text">{problem}</p>}
      </form>
      <div className="flex min-w-0 flex-col gap-2">
        <span className="text-caption text-muted">Added to your SSH config</span>
        <pre data-selectable className="m-0 overflow-x-auto rounded-[var(--radius-control)] border border-line bg-page p-4 font-mono text-code text-soft">
          {lines}
        </pre>
        <p className="m-0 text-caption text-muted">
          Only these lines change. The config is backed up first, and the key is locked so only you can read it, as SSH needs.
        </p>
      </div>
    </Card>
  );
}

function Field({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <label className="flex flex-col gap-1">
      <span className="text-caption text-soft">{label}</span>
      {children}
      {hint && <span className="text-caption text-muted">{hint}</span>}
    </label>
  );
}

function RemoveDialog({ server, onClose, onRemoved }: { server: SshServer; onClose: () => void; onRemoved: () => void }) {
  const ours = server.identityFile.startsWith('~/.ssh/keys/');
  const [deleteKey, setDeleteKey] = useState(ours);
  const [problem, setProblem] = useState<string | null>(null);
  return (
    <Dialog
      title={`Remove ${server.name}?`}
      onClose={onClose}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="danger" onClick={() => api.ssh.remove(server.name, ours && deleteKey).then(onRemoved, (error) => setProblem(errorText(error)))}>
            Remove
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3">
        <p className="m-0">Its lines come out of your SSH config, which is backed up first. Your own entries stay as they are.</p>
        {ours && (
          <Checkbox checked={deleteKey} onCheckedChange={setDeleteKey}>
            <span className="text-ink">Also delete Handyman's copy of the key</span>
          </Checkbox>
        )}
        {problem && <p className="m-0 text-caption text-danger-text">{problem}</p>}
      </div>
    </Dialog>
  );
}

function TrustDialog({ trusting, onTrust, onClose }: { trusting: Trusting; onTrust: () => void; onClose: () => void }) {
  const { name, test } = trusting;
  const github = name === 'github.com';
  return (
    <Dialog
      title={github ? "Trust GitHub's key?" : `Trust ${name}'s key?`}
      onClose={onClose}
      wide
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant={test.published === false ? 'danger' : 'main'} onClick={onTrust}>
            Trust and connect
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3">
        <p className="m-0">
          This is the first connection to <span className="font-mono text-code text-ink">{test.host}</span>. Check that its key
          matches what your server provider shows, such as the server's system log in the AWS console. SSH then remembers it,
          and warns if it ever changes.
        </p>
        {test.published === false && (
          <p className="m-0 flex items-start gap-2 text-danger-text">
            <TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
            This isn't the key GitHub publishes. Something on this network may be in the way: don't trust it here.
          </p>
        )}
        <ul className="m-0 flex list-none flex-col gap-1 rounded-[var(--radius-control)] border border-line bg-page p-3">
          {test.fingerprints.map((print) => (
            <li key={print} data-selectable className="font-mono text-code break-all text-ink">
              {print}
            </li>
          ))}
        </ul>
      </div>
    </Dialog>
  );
}

const AGENT_TEXT = {
  running: 'Running. A key added to it is unlocked until you sign out',
  stopped: "Stopped. Start it so a key's passphrase is asked once, not every time",
  disabled: "Off, as Windows ships it. Turn it on so a key's passphrase is asked once, not every time",
  missing: "Not on this PC. It comes with Windows' OpenSSH client",
} as const;

/** The SSH agent, Git and the config file. */
function ThisPc({ view, onChanged }: { view: SshOverview; onChanged: () => void }) {
  const [busy, setBusy] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [askingGit, setAskingGit] = useState(false);
  const { agent, git, gitUsesWindowsSsh } = view.tools;

  const run = (what: string, work: () => Promise<unknown>) => {
    setBusy(what);
    setProblem(null);
    work()
      .then(onChanged, (error) => setProblem(errorText(error)))
      .finally(() => setBusy(null));
  };

  return (
    <Group title="This PC">
      <Row icon={ShieldCheck} title="SSH agent" description={AGENT_TEXT[agent]}>
        {(agent === 'stopped' || agent === 'disabled') && (
          <Button size="sm" disabled={busy !== null} onClick={() => run('agent', api.ssh.agentOn)}>
            {busy === 'agent' && <LoaderCircle className="animate-spin" />} Turn on
          </Button>
        )}
        {agent === 'running' && view.github.key && (
          <Button size="sm" onClick={() => api.ssh.addToAgent().catch((error) => setProblem(errorText(error)))}>
            Add the GitHub key
          </Button>
        )}
      </Row>
      {git && (
        <Row
          icon={GitBranch}
          title="Git uses Windows' SSH"
          description={
            gitUsesWindowsSsh
              ? "Yes, so the agent's keys work for Git too"
              : "No. Git for Windows uses its own copy of SSH, which doesn't see Windows' agent"
          }
        >
          {!gitUsesWindowsSsh && (
            <Button size="sm" disabled={busy !== null} onClick={() => setAskingGit(true)}>
              Change
            </Button>
          )}
        </Row>
      )}
      <Row
        icon={FileKey}
        title="SSH config"
        description={
          <span className="flex flex-col">
            <span data-selectable className="font-mono text-code break-all">
              {view.config}
            </span>
            <span>Backed up to .ssh\handyman-backups before every change</span>
          </span>
        }
      />
      {problem && <p className="m-0 px-4 py-3 text-caption text-danger-text">{problem}</p>}
      {askingGit && (
        <Dialog
          title="Point Git at Windows' SSH?"
          onClose={() => setAskingGit(false)}
          actions={
            <>
              <Button onClick={() => setAskingGit(false)}>Cancel</Button>
              <Button
                variant="main"
                onClick={() => {
                  setAskingGit(false);
                  run('git', api.ssh.gitUseWindows);
                }}
              >
                Change it
              </Button>
            </>
          }
        >
          <div className="flex flex-col gap-3">
            <p className="m-0">Handyman runs this once. It changes Git's settings for every repository:</p>
            <pre data-selectable className="m-0 overflow-x-auto rounded-[var(--radius-control)] border border-line bg-page p-3 font-mono text-code text-ink">
              git config --global core.sshCommand C:/Windows/System32/OpenSSH/ssh.exe
            </pre>
            <p className="m-0">
              To undo it: <span className="font-mono text-code">git config --global --unset core.sshCommand</span>
            </p>
          </div>
        </Dialog>
      )}
    </Group>
  );
}
