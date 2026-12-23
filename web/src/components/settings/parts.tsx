import type { UseQueryResult } from "@tanstack/react-query";
import { useState, type ReactNode } from "react";
import { ErrorState } from "../error-state";
import { Panel } from "../panel";
import { SkeletonPanel } from "../skeleton";

/** A titled group of settings. */
export function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Panel title={title} className="shrink-0">
      <div className="divide-y divide-line">{children}</div>
    </Panel>
  );
}

type RowProps = {
  label: string;
  /** The current value or state. */
  detail?: ReactNode;
  /** The control. */
  children?: ReactNode;
};

/** One setting: what it is at the left, its control at the right. */
export function Row({ label, detail, children }: RowProps) {
  return (
    <div className="flex min-h-14 flex-wrap items-center gap-x-4 gap-y-2 py-2.5 first:pt-0 last:pb-0">
      <div className="min-w-0 flex-1 basis-44">
        <div className="font-medium">{label}</div>
        {detail !== undefined && detail !== null && (
          <div className="min-h-4.5 text-sm break-words text-muted">{detail}</div>
        )}
      </div>
      {children && <div className="ml-auto flex shrink-0 items-center gap-2">{children}</div>}
    </div>
  );
}

/** A path or command, which may be long. */
export function Path({ children }: { children: string }) {
  return <span className="font-mono text-xs break-all">{children}</span>;
}

/** Remembers that something was just done, to say so in place. */
export function useDone() {
  const [done, setDone] = useState(false);
  return { done, mark: () => setDone(true) };
}

type LoadedProps<Data> = {
  query: UseQueryResult<Data>;
  /** Rows of the skeleton, one per group. */
  skeleton: number[];
  children: (data: Data) => ReactNode;
};

/** Shows the groups once their data is there, a skeleton in their shape before that. */
export function Loaded<Data>({ query, skeleton, children }: LoadedProps<Data>) {
  if (query.data !== undefined) return children(query.data);
  if (query.isError) {
    return <ErrorState error={query.error} onRetry={() => void query.refetch()} />;
  }

  return skeleton.map((rows, index) => (
    <SkeletonPanel key={index} rows={rows} className="shrink-0" />
  ));
}
