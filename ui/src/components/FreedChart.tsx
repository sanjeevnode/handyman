import { useState } from 'react';

import { size } from '@/lib/format';
import { cn } from '@/lib/utils';

const dayMonth = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short' });

/** The Monday each bar's week starts on, oldest first; the last is this week. */
function weekStarts(count: number, now = new Date()) {
  const monday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - ((now.getDay() + 6) % 7));
  return Array.from(
    { length: count },
    (_, i) => new Date(monday.getFullYear(), monday.getMonth(), monday.getDate() - (count - 1 - i) * 7),
  );
}

/** A round top for the axis: 1, 2, 2.5 or 5 times a power of ten, in the unit the largest value reads in. */
function niceTop(bytes: number) {
  if (bytes <= 0) return 1024 ** 3;
  const unit = bytes >= 1024 ** 3 ? 1024 ** 3 : bytes >= 1024 ** 2 ? 1024 ** 2 : 1024;
  const value = bytes / unit;
  const power = 10 ** Math.floor(Math.log10(value));
  const step = [1, 2, 2.5, 5, 10].find((m) => m * power >= value) ?? 10;
  return step * power * unit;
}

/**
 * Space freed in each of the last weeks, as columns. One series: past weeks in grey and
 * this week in Teal, with its value written over it. Every value is on hover and focus,
 * and in a table for screen readers.
 */
export function FreedChart({ weeks }: { weeks: number[] }) {
  const [active, setActive] = useState<number | null>(null);
  const starts = weekStarts(weeks.length);
  const top = niceTop(Math.max(...weeks, 0));
  const now = weeks.length - 1;
  const label = (i: number) => dayMonth.format(starts[i]);
  const long = (i: number) => (i === now ? 'This week so far' : `Week of ${dayMonth.format(starts[i])}`);

  return (
    <figure className="m-0 flex flex-col gap-2">
      <div className="grid grid-cols-[44px_1fr] gap-x-2">
        {/* The axis: three values, from the top down. */}
        <div className="relative h-[132px] text-caption text-muted tabular-nums" aria-hidden>
          {[1, 0.5, 0].map((share) => (
            <span key={share} className="absolute right-0 -translate-y-1/2" style={{ top: `${(1 - share) * 100}%` }}>
              {share === 0 ? '0' : size(top * share).replace('.0 ', ' ')}
            </span>
          ))}
        </div>
        <div className="relative h-[132px]">
          {[1, 0.5, 0].map((share) => (
            <span
              key={share}
              className={cn('absolute inset-x-0 h-px', share === 0 ? 'bg-[rgb(255_255_255/0.18)]' : 'bg-line')}
              style={{ top: `${(1 - share) * 100}%` }}
              aria-hidden
            />
          ))}
          <div className="absolute inset-0 flex">
            {weeks.map((bytes, i) => {
              const isNow = i === now;
              const lit = active === i;
              const height = bytes > 0 ? Math.max(2, (bytes / top) * 132) : 0;
              return (
                <button
                  key={i}
                  type="button"
                  aria-label={`${long(i)}: ${bytes > 0 ? size(bytes) : 'nothing'} freed`}
                  onPointerEnter={() => setActive(i)}
                  onPointerLeave={() => setActive(null)}
                  onFocus={() => setActive(i)}
                  onBlur={() => setActive(null)}
                  className="group relative flex h-full flex-1 items-end justify-center focus-visible:outline-offset-0"
                >
                  {isNow && bytes > 0 && active === null && (
                    <span
                      className="absolute left-1/2 -translate-x-1/2 text-caption whitespace-nowrap text-ink tabular-nums"
                      style={{ bottom: height + 4 }}
                    >
                      {size(bytes)}
                    </span>
                  )}
                  <span
                    className={cn(
                      'block w-[min(24px,56%)] rounded-t-[4px] transition-colors duration-150',
                      isNow ? (lit ? 'bg-chart-now-hover' : 'bg-chart-now') : lit ? 'bg-chart-hover' : 'bg-chart',
                    )}
                    style={{ height }}
                  />
                  {lit && (
                    <span
                      role="tooltip"
                      className="pointer-events-none absolute left-1/2 z-10 flex -translate-x-1/2 flex-col rounded-[var(--radius-control)] border border-field bg-raised px-2.5 py-1.5 text-left whitespace-nowrap shadow-[0_8px_24px_rgb(0_0_0/0.4)]"
                      style={{ bottom: height + 8 }}
                    >
                      <span className="font-semibold text-ink tabular-nums">{bytes > 0 ? size(bytes) : 'Nothing'}</span>
                      <span className="flex items-center gap-1.5 text-caption text-muted">
                        <span className={cn('h-0.5 w-2.5 rounded-full', isNow ? 'bg-chart-now' : 'bg-chart')} aria-hidden />
                        {long(i)}
                      </span>
                    </span>
                  )}
                </button>
              );
            })}
          </div>
        </div>
        <span />
        <div className="flex pt-1.5 text-caption text-muted tabular-nums" aria-hidden>
          {weeks.map((_, i) => (
            <span key={i} className={cn('flex-1 truncate text-center', i === now && 'text-soft')}>
              {label(i)}
            </span>
          ))}
        </div>
      </div>
      <table className="sr-only">
        <caption>Space freed by week</caption>
        <tbody>
          {weeks.map((bytes, i) => (
            <tr key={i}>
              <th scope="row">{long(i)}</th>
              <td>{size(bytes)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </figure>
  );
}
