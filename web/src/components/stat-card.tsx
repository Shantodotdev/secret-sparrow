import { Link, type LinkProps } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { Bone } from "./skeleton";

type StatCardProps = {
  label: string;
  /** Undefined shows a placeholder of the same size. */
  value: ReactNode;
  /** Colors the value, for a count that needs attention. */
  tone?: "yellow" | "red";
  to?: LinkProps["to"];
  params?: Record<string, string>;
};

/** One number with its name. */
export function StatCard({ label, value, tone, to, params }: StatCardProps) {
  const content = (
    <>
      <span className="block truncate text-sm font-medium text-muted">{label}</span>
      <span
        className={`block truncate text-2xl font-semibold tracking-tight tabular-nums ${tone === "red" ? "text-red" : tone === "yellow" ? "text-yellow" : ""}`}
      >
        {value === undefined ? <Bone className="my-1.5 inline-block h-6 w-12" /> : value}
      </span>
    </>
  );
  const shape = "panel block min-w-0 px-4.5 py-3.5";

  return to ? (
    <Link
      to={to}
      params={params as LinkProps["params"]}
      className={`${shape} transition-colors hover:border-line-hover hover:bg-hover`}
    >
      {content}
    </Link>
  ) : (
    <div className={shape}>{content}</div>
  );
}
