import { Keyboard } from 'lucide-react';
import { useEffect, useId, useState, type KeyboardEvent } from 'react';

import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { api } from '@/lib/api';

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
  return [event.metaKey && 'Win', event.ctrlKey && 'Ctrl', event.altKey && 'Alt', event.shiftKey && 'Shift'].filter(
    Boolean,
  ) as string[];
}

/**
 * A keyboard shortcut: type it, or press Record and then the keys. While recording, the
 * app's own shortcuts are paused, so pressing a task's current keys doesn't run it.
 */
export function KeyRecorder({ keys, onChange }: { keys: string; onChange: (keys: string) => void }) {
  const [recording, setRecording] = useState(false);
  const [held, setHeld] = useState('');
  const id = useId();

  useEffect(() => {
    if (!recording) return;
    document.getElementById(id)?.focus();
    void api.shortcuts.pause(true);
    return () => void api.shortcuts.pause(false);
  }, [recording, id]);

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (!recording) return;
    event.preventDefault();
    const mods = modifiers(event);
    const key = keyName(event.code);
    if (!key) {
      setHeld(mods.length ? `${mods.join('+')}+…` : '');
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
    <div className="flex flex-col gap-1.5 pl-7">
      <div className="flex items-center gap-2">
        <Input
          aria-label="Keyboard shortcut"
          className="w-[240px] font-mono text-code"
          placeholder="Ctrl+Alt+1"
          value={recording ? held || 'Press the keys…' : keys}
          readOnly={recording}
          onChange={(event) => onChange(event.target.value)}
          onKeyDown={onKeyDown}
          onKeyUp={(event) => recording && setHeld(modifiers(event).length ? `${modifiers(event).join('+')}+…` : '')}
          onBlur={() => setRecording(false)}
          id={id}
        />
        <Button size="sm" onClick={() => setRecording(!recording)}>
          <Keyboard /> {recording ? 'Cancel' : 'Record'}
        </Button>
      </div>
      <span className="text-caption text-muted">
        Use Ctrl, Alt or Win with a letter, a number or F1 to F12. It works anywhere, even with this window closed. If
        Windows takes a Win shortcut before Handyman sees it, type it instead, such as Win+Ctrl+Alt+1.
      </span>
    </div>
  );
}
