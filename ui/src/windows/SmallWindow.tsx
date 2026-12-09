import type { ReactNode } from 'react';

/**
 * The frame of Handyman's small windows (the confirmation box, the quick menu): a strip
 * to drag it by with the logo, the content, and a footer for keys and buttons.
 */
export function SmallWindow({ children, footer, label }: { children: ReactNode; footer?: ReactNode; label: string }) {
  return (
    <div className="flex h-full flex-col border border-field bg-page" role="dialog" aria-label={label}>
      <header data-tauri-drag-region className="flex h-9 shrink-0 items-center gap-2 bg-chrome px-4">
        <span
          data-tauri-drag-region
          className="flex size-4 items-center justify-center bg-brand text-[10px] font-semibold text-white logo-mark"
          aria-hidden
        >
          H
        </span>
        <span data-tauri-drag-region className="text-caption text-muted">
          Handyman
        </span>
      </header>
      <div className="flex min-h-0 flex-1 flex-col">{children}</div>
      {footer && (
        <footer className="flex shrink-0 items-center gap-2 border-t border-line bg-chrome px-6 py-4">{footer}</footer>
      )}
    </div>
  );
}

/** A key hint in a footer: "Enter yes". */
export function KeyHint({ keys, children }: { keys: string; children: ReactNode }) {
  return (
    <span className="flex items-center gap-1.5 text-caption text-muted">
      <kbd className="keycap">{keys}</kbd>
      {children}
    </span>
  );
}
