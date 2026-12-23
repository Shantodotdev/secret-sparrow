/** The short check code of a value: equal codes mean equal values. Short values have none. */
export function Fingerprint({ value }: { value: string | null }) {
  return (
    <span
      className="inline-flex h-5.5 w-20 shrink-0 items-center justify-center rounded-sm border border-line bg-field font-mono text-xs text-soft"
      title={value ? "Fingerprint" : "Too short for a fingerprint"}
    >
      {value ?? "–"}
    </span>
  );
}
