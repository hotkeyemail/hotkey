export type ToggleProps = {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: string;
};

/** Controlled, keyboard-accessible switch. Import the package styles once. */
export function Toggle({ checked, onChange, label }: ToggleProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-label={label}
      aria-checked={checked}
      data-slot="toggle"
      className="toggle select-none cursor-default"
      onClick={() => onChange(!checked)}
    >
      <span />
    </button>
  );
}
