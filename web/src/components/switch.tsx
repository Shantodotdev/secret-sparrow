type SwitchProps = {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: string;
  disabled?: boolean;
};

/** An on/off setting that applies at once. The label is for screen readers; show your own. */
export function Switch({ checked, onChange, label, disabled }: SwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`relative h-5 w-9 shrink-0 rounded-full border transition-colors disabled:opacity-50 ${checked ? "border-primary bg-primary" : "border-line-hover bg-field"}`}
    >
      <span
        className={`absolute top-0.5 left-0.5 size-3.5 rounded-full transition-transform ${checked ? "translate-x-4 bg-on-primary" : "bg-soft"}`}
      />
    </button>
  );
}
