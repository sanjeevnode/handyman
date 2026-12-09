import { cn } from '@/lib/utils';

type SwitchProps = {
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
  label: string;
  disabled?: boolean;
};

/** On: Teal track, white knob. Off: outlined in Light Grey at 55%. Square knob, cut track. */
export function Switch({ checked, onCheckedChange, label, disabled }: SwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onCheckedChange(!checked)}
      className={cn(
        'relative h-5 w-10 shrink-0 cut-sm disabled:opacity-50',
        checked ? 'bg-action' : 'border border-off bg-transparent',
      )}
    >
      <span
        className={cn(
          'absolute top-1/2 -translate-y-1/2 transition-[left]',
          checked ? 'left-[23px] size-3.5 bg-white' : 'left-[3px] size-3 bg-off',
        )}
      />
    </button>
  );
}
