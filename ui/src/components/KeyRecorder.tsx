import { Keyboard, X } from 'lucide-react';
import { useEffect, useRef, useState, type KeyboardEvent } from 'react';

import { Keys } from '@/components/Keys';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { api } from '@/lib/api';
import { cn } from '@/lib/utils';

/** Keys that end a shortcut, by `KeyboardEvent.code`, written the way Handyman writes them. */
const NAMED: Record<string, string> = {
  Space: 'Space',
  Enter: 'Enter',
  Tab: 'Tab',
  Backspace: 'Backspace',
  Delete: 'Delete',
  Insert: 'Insert',
  Home: 'Home',
  End: 'End',
  PageUp: 'PageUp',
  PageDown: 'PageDown',
  ArrowUp: 'Up',
  ArrowDown: 'Down',
  ArrowLeft: 'Left',
  ArrowRight: 'Right',
  Escape: 'Escape',
  Pause: 'Pause',
  PrintScreen: 'PrintScreen',
  Minus: '-',
  Equal: '=',
  BracketLeft: '[',
  BracketRight: ']',
  Semicolon: ';',
  Quote: "'",
  Comma: ',',
  Period: '.',
  Slash: '/',
  Backslash: '\\',
  Backquote: '`',
};

/** The key a `KeyboardEvent.code` stands for, or null for a modifier or a key a shortcut can't use. */
function keyName(code: string): string | null {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) return code;
  return NAMED[code] ?? null;
}

function modifiers(event: KeyboardEvent) {
  return [event.metaKey && 'Win', event.ctrlKey && 'Ctrl', event.altKey && 'Alt', event.shiftKey && 'Shift'].filter(Boolean) as string[];
}

/**
 * A keyboard shortcut, shown as keycaps. Record listens for the keys; while it listens the
 * app's own shortcuts are paused, so pressing a task's current keys doesn't run it. Keys
 * Windows keeps for itself can be typed instead.
 */
export function KeyRecorder({ keys, onChange }: { keys: string; onChange: (keys: string) => void }) {
  const [recording, setRecording] = useState(false);
  const [typing, setTyping] = useState(false);
  const [held, setHeld] = useState('');
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!recording) return;
    box.current?.focus();
    void api.shortcuts.pause(true);
    return () => void api.shortcuts.pause(false);
  }, [recording]);

  function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (!recording) return;
    event.preventDefault();
    const mods = modifiers(event);
    const key = keyName(event.code);
    if (!key) {
      setHeld(mods.join('+'));
      return;
    }
    if (mods.length === 0 && key === 'Escape') {
      setRecording(false);
      return;
    }
    setHeld('');
    setRecording(false);
    onChange([...mods, key].join('+'));
  }

  return (
    <div className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center gap-2">
        <div
          ref={box}
          tabIndex={recording ? 0 : -1}
          aria-label={recording ? 'Press the keys for the shortcut' : 'Keyboard shortcut'}
          onKeyDown={onKeyDown}
          onKeyUp={(event) => recording && setHeld(modifiers(event).join('+'))}
          onBlur={() => setRecording(false)}
          className={cn(
            'flex h-9 min-w-[220px] items-center rounded-[var(--radius-control)] border px-2 outline-none',
            recording ? 'border-action-text bg-page' : 'border-field bg-raised',
          )}
        >
          {recording ? (
            held ? (
              <Keys keys={`${held}+…`} />
            ) : (
              <span className="text-muted">Press the keys…</span>
            )
          ) : keys ? (
            <Keys keys={keys} />
          ) : (
            <span className="text-muted">None</span>
          )}
        </div>
        <Button size="sm" onMouseDown={(event) => event.preventDefault()} onClick={() => setRecording(!recording)}>
          <Keyboard /> {recording ? 'Cancel' : keys ? 'Change' : 'Record keys'}
        </Button>
        {keys && !recording && (
          <Button size="sm" variant="quiet" onClick={() => onChange('')}>
            <X /> Remove
          </Button>
        )}
      </div>
      {typing ? (
        <Input
          aria-label="Type the shortcut"
          className="w-[220px] font-mono text-code"
          placeholder="Win+Ctrl+Alt+1"
          value={keys}
          autoFocus
          onChange={(event) => onChange(event.target.value)}
          onBlur={() => setTyping(false)}
        />
      ) : null}
      <span className="text-caption text-muted">
        Use Ctrl, Alt or Win with a letter, a number or F1 to F12.{' '}
        {!typing && (
          <button type="button" className="text-action-text hover:underline" onClick={() => setTyping(true)}>
            Type it instead
          </button>
        )}
        {!typing && ' if Windows takes the keys before Handyman sees them.'}
      </span>
    </div>
  );
}
