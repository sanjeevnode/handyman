import { getCurrentWindow } from '@tauri-apps/api/window';
import { Minus, Square, X } from 'lucide-react';

import { inApp } from '@/lib/tauri';

/**
 * Handyman draws its own title bar on the same surface as the side menu, as Windows 11
 * apps do. The bar drags the window; double-clicking it maximises.
 */
export function TitleBar() {
  const win = inApp ? getCurrentWindow() : null;
  const buttonClass = 'flex h-10 w-[46px] items-center justify-center text-soft transition-colors hover:bg-hover hover:text-ink';

  return (
    <header data-tauri-drag-region className="flex h-10 shrink-0 items-center bg-chrome">
      <div data-tauri-drag-region className="flex flex-1 items-center gap-2.5 pl-4">
        <span
          data-tauri-drag-region
          className="flex size-5 items-center justify-center bg-brand text-[11px] font-semibold text-white logo-mark"
          aria-hidden
        >
          H
        </span>
        <span data-tauri-drag-region className="text-caption text-soft">
          Handyman
        </span>
      </div>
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
        className="flex h-10 w-[46px] items-center justify-center text-soft transition-colors hover:bg-[#c42b1c] hover:text-white"
        onClick={() => win?.close()}
      >
        <X size={15} strokeWidth={1.5} />
      </button>
    </header>
  );
}
