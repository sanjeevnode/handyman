import { useEffect, type ReactNode } from 'react';

import { Card } from '@/components/ui/card';

type DialogProps = { title: string; children: ReactNode; actions: ReactNode; onClose: () => void };

/** A box over the screen that needs an answer. Escape closes it. */
export function Dialog({ title, children, actions, onClose }: DialogProps) {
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
        className="flex w-full max-w-[440px] flex-col gap-3 p-5 shadow-[0_16px_48px_rgb(0_0_0/0.5)]"
        onClick={(event) => event.stopPropagation()}
      >
        <h2 className="m-0 text-subtitle">{title}</h2>
        <div className="text-soft">{children}</div>
        <div className="mt-2 flex justify-end gap-2">{actions}</div>
      </Card>
    </div>
  );
}
