/**
 * A hidden value: the same dots whatever its length. Give `length` only where the number of
 * characters is meant to be shown.
 */
export function Masked({ length }: { length?: number }) {
  return (
    <span className="inline-flex min-w-0 items-baseline gap-2">
      <span
        aria-label="Hidden value"
        role="img"
        className="font-mono tracking-widest text-soft select-none"
      >
        ••••••••••••
      </span>
      {length !== undefined && (
        <span className="text-xs whitespace-nowrap text-muted tabular-nums">
          {length} characters
        </span>
      )}
    </span>
  );
}
