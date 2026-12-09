import { Card } from '@/components/ui/card';

type ComingSoonProps = { title: string; phase: number; what: string };

/** A placeholder for screens that later phases build. The finished designs are on the design canvas. */
export function ComingSoon({ title, phase, what }: ComingSoonProps) {
  return (
    <div className="flex flex-col gap-6">
      <h1 className="m-0 font-display text-title">{title}</h1>
      <Card className="flex max-w-[640px] flex-col gap-1 p-4">
        <span className="text-caption font-semibold text-action-text">Comes in phase {phase}</span>
        <p className="m-0 text-soft">{what}</p>
      </Card>
    </div>
  );
}
