import { cn } from '@/lib/utils';

type SwitchProps = {
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
  label: string;
  disabled?: boolean;
  /** Shows "On" or "Off" before the switch, as Windows does in settings. */
  showState?: boolean;
};

/** A Windows toggle: Teal when on, outlined when off. */
export function Switch({ checked, onCheckedChange, label, disabled, showState }: SwitchProps) {
  const toggle = (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={(event) => {
        event.stopPropagation();
        onCheckedChange(!checked);
      }}
      className={cn(
        'relative h-5 w-10 shrink-0 rounded-full transition-colors duration-150 disabled:opacity-50',
        checked ? 'border border-action bg-action hover:bg-action-hover' : 'border border-off bg-transparent hover:bg-hover',
      )}
    >
      <span
        className={cn(
          'absolute top-1/2 -translate-y-1/2 rounded-full transition-[left,width,height] duration-150 ease-[var(--ease-out)]',
          checked ? 'left-[22px] size-3 bg-white' : 'left-[4px] size-2.5 bg-off',
        )}
      />
    </button>
  );
  if (!showState) return toggle;
  return (
    <span className="flex items-center gap-3">
      <span className="w-6 text-right text-soft">{checked ? 'On' : 'Off'}</span>
      {toggle}
    </span>
  );
}
