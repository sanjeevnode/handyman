import { useEffect, type ReactNode } from 'react';

import { Card } from '@/components/ui/card';
import { cn } from '@/lib/utils';

type DialogProps = { title: string; children: ReactNode; actions: ReactNode; onClose: () => void; wide?: boolean };

/** A box over the screen that needs an answer, as in Windows 11. Escape closes it. */
export function Dialog({ title, children, actions, onClose, wide }: DialogProps) {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => event.key === 'Escape' && onClose();
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onClose]);

  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-[rgb(0_0_0/0.55)] p-6" onClick={onClose}>
      <Card
        role="dialog"
        aria-modal="true"
        aria-label={title}
        className={cn(
          'flex max-h-full w-full flex-col overflow-hidden shadow-[0_16px_48px_rgb(0_0_0/0.5)]',
          wide ? 'max-w-[560px]' : 'max-w-[460px]',
        )}
        onClick={(event) => event.stopPropagation()}
      >
        <div className="flex min-h-0 flex-col gap-3 p-6">
          <h2 className="m-0 text-subtitle">{title}</h2>
          {/* Long content scrolls here, so the title and the buttons stay in view. */}
          <div className="-mx-1 min-h-0 overflow-y-auto px-1 text-soft">{children}</div>
        </div>
        <div className="flex justify-end gap-2 border-t border-line bg-page px-6 py-4">{actions}</div>
      </Card>
    </div>
  );
}
