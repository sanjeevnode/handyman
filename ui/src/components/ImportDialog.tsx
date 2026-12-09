import { TriangleAlert } from 'lucide-react';
import { useMemo, useState, type ReactNode } from 'react';

import { Dialog } from '@/components/Dialog';
import { Keys } from '@/components/Keys';
import { StepSummary } from '@/components/StepFields';
import { Button } from '@/components/ui/button';
import { api, errorText } from '@/lib/api';
import { runsText, shortcutOf } from '@/lib/describe';
import { conditionText, list } from '@/lib/format';
import { useModules } from '@/lib/modules';
import { actionsByKind, iconFor } from '@/lib/owners';
import type { ImportView } from '@/lib/types';

/** A heading and its lines inside the import box. */
function Part({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-2 border-t border-line pt-4">
      <h3 className="m-0 text-body font-semibold text-ink">{title}</h3>
      {children}
    </section>
  );
}

/**
 * A task from a recipe file, shown in full before it is added: when it runs, what must be
 * true, every step with its settings and exactly what it runs, and the file itself. It is
 * added switched off.
 */
export function ImportDialog({ view, onClose, onAdded }: { view: ImportView; onClose: () => void; onAdded: (id: number) => void }) {
  const { modules } = useModules();
  const actions = useMemo(() => actionsByKind(modules), [modules]);
  const [adding, setAdding] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const { recipe, notes } = view;
  const keys = shortcutOf(recipe);
  const runs = runsText(recipe);

  async function add() {
    setAdding(true);
    setProblem(null);
    try {
      onAdded(await api.files.importTask(recipe));
    } catch (error) {
      setProblem(errorText(error));
      setAdding(false);
    }
  }

  return (
    <Dialog
      wide
      title={`Add "${recipe.name}"?`}
      onClose={onClose}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="main" disabled={adding} onClick={() => void add()}>
            {adding ? 'Adding…' : 'Add task, switched off'}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <p className="m-0">
          Read what it does first. It's added switched off, so nothing runs until you turn it on.
        </p>
        {notes.map((note) => (
          <p key={note} className="m-0 flex items-start gap-2 text-warn">
            <TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden /> {note}
          </p>
        ))}

        <Part title="When it runs">
          <p className="m-0 flex flex-wrap items-center gap-2 text-ink">
            {runs && <span>{runs}</span>}
            {keys && (
              <>
                {runs && <span className="text-muted">or</span>}
                <Keys keys={keys} />
              </>
            )}
          </p>
          {recipe.if.length > 0 && <p className="m-0">Only if {list(recipe.if.map(conditionText))}.</p>}
        </Part>

        <Part title={recipe.do.length === 1 ? 'What it does' : 'What it does, in order'}>
          <ol className="m-0 flex list-none flex-col gap-4 p-0">
            {recipe.do.map((step, index) => {
              const action = actions.get(step.type);
              const Icon = iconFor(action?.module.id);
              return (
                <li key={index} className="flex gap-3">
                  <Icon className="mt-0.5 size-5 shrink-0 text-soft" strokeWidth={1.5} aria-hidden />
                  <div className="flex min-w-0 flex-1 flex-col gap-2">
                    <span className="flex flex-col">
                      <span className="text-ink">{action?.name ?? step.type}</span>
                      <span className="text-caption text-muted">
                        {!action
                          ? 'No module offers this step.'
                          : action.module.on
                            ? action.module.name
                            : `${action.module.name} is turned off in Settings, so it won't run until that's on.`}
                      </span>
                    </span>
                    <StepSummary step={step} />
                  </div>
                </li>
              );
            })}
          </ol>
        </Part>

        <details className="border-t border-line pt-4">
          <summary className="cursor-pointer text-ink">The file as it is</summary>
          <p data-selectable className="mt-2 mb-1.5 font-mono text-caption break-all">
            {view.path}
          </p>
          <pre
            data-selectable
            className="m-0 max-h-[240px] overflow-auto rounded-[var(--radius-control)] border border-line bg-page px-3 py-2 font-mono text-code whitespace-pre-wrap [overflow-wrap:anywhere] text-ink"
          >
            {view.file}
          </pre>
        </details>

        {problem && <p className="m-0 text-danger-text">{problem}</p>}
      </div>
    </Dialog>
  );
}
