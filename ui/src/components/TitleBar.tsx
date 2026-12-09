import { getCurrentWindow } from '@tauri-apps/api/window';
import { Minus, Square, X } from 'lucide-react';

import { inApp } from '@/lib/tauri';

/**
 * Handyman draws its own title bar so it matches the side menu (#151516).
 * The bar itself drags the window; double-clicking it maximises.
 */
export function TitleBar() {
  const win = inApp ? getCurrentWindow() : null;
  const buttonClass = 'flex h-8 w-[46px] items-center justify-center text-muted hover:bg-raised hover:text-ink';

  return (
    <header data-tauri-drag-region className="flex h-8 shrink-0 items-center justify-between bg-chrome pl-3">
      <span data-tauri-drag-region className="text-caption text-muted">
        Handyman
      </span>
      <div className="flex">
        <button type="button" aria-label="Minimise" className={buttonClass} onClick={() => win?.minimize()}>
          <Minus size={14} strokeWidth={1.5} />
        </button>
        <button type="button" aria-label="Maximise" className={buttonClass} onClick={() => win?.toggleMaximize()}>
          <Square size={11} strokeWidth={1.5} />
        </button>
        <button
          type="button"
          aria-label="Close to the tray"
          title="Handyman keeps running in the tray"
          className="flex h-8 w-[46px] items-center justify-center text-muted hover:bg-danger hover:text-white"
          onClick={() => win?.close()}
        >
          <X size={15} strokeWidth={1.5} />
        </button>
      </div>
    </header>
  );
}
