import type { ReactNode } from "react";

export type Tone = "neutral" | "blue" | "green" | "yellow" | "red" | "purple" | "cyan";

/** Status colors with their quiet backgrounds. */
export const TONES: Record<Tone, string> = {
  neutral: "bg-selected text-soft",
  blue: "bg-blue-tint text-blue",
  green: "bg-green-tint text-green",
  yellow: "bg-yellow-tint text-yellow",
  red: "bg-red-tint text-red",
  purple: "bg-purple-tint text-purple",
  cyan: "bg-cyan-tint text-cyan",
};

export function Badge({ tone = "neutral", children }: { tone?: Tone; children: ReactNode }) {
  return (
    <span
      className={`inline-flex h-5.5 min-w-5.5 shrink-0 items-center justify-center gap-1 rounded-full px-2 text-xs font-medium whitespace-nowrap tabular-nums ${TONES[tone]}`}
    >
      {children}
    </span>
  );
}
