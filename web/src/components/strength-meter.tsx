const LEVELS = [
  { word: "Very weak", bar: "bg-red", text: "text-red" },
  { word: "Weak", bar: "bg-red", text: "text-red" },
  { word: "Fair", bar: "bg-yellow", text: "text-yellow" },
  { word: "Strong", bar: "bg-green", text: "text-green" },
  { word: "Very strong", bar: "bg-green", text: "text-green" },
];

/** Four steps with the strength in words. A null score shows the empty meter. */
export function StrengthMeter({ score }: { score: number | null }) {
  const level = score === null ? null : LEVELS[Math.max(0, Math.min(4, Math.round(score)))]!;
  const filled = score === null ? 0 : Math.max(1, Math.min(4, Math.round(score)));

  return (
    <div className="flex flex-col gap-1">
      <div
        role="meter"
        aria-label="Password strength"
        aria-valuemin={0}
        aria-valuemax={4}
        aria-valuenow={score ?? 0}
        aria-valuetext={level?.word ?? "Not rated"}
        className="grid grid-cols-4 gap-1"
      >
        {[0, 1, 2, 3].map((step) => (
          <span
            key={step}
            className={`h-1.5 rounded-full ${step < filled ? level!.bar : "bg-selected"}`}
          />
        ))}
      </div>
      <span className={`h-4 text-xs font-medium ${level?.text ?? "text-muted"}`}>
        {level?.word}
      </span>
    </div>
  );
}

/** A plain bar for a share of a total. */
export function Progress({ value, max, label }: { value: number; max: number; label: string }) {
  const share = max > 0 ? Math.min(1, Math.max(0, value / max)) : 0;

  return (
    <div
      role="progressbar"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={max}
      aria-valuenow={value}
      className="h-1.5 w-full overflow-hidden rounded-full bg-selected"
    >
      <div className="h-full rounded-full bg-focus" style={{ width: `${share * 100}%` }} />
    </div>
  );
}
