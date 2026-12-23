import { useState } from "react";
import type { ProjectDetail, RunRecord } from "../../lib/api";
import { count } from "../../lib/format";
import { moveBetweenRows } from "../../lib/focus";
import { visibleCommand, visibleText } from "../../lib/untrusted";
import { Badge } from "../badge";
import { EmptyState } from "../empty-state";
import { Icon } from "../icon";
import { RelativeTime } from "../relative-time";
import { SkeletonRows } from "../skeleton";

export function RunsSkeleton() {
  return (
    <div className="min-h-0 flex-1 overflow-hidden panel p-1.5">
      <SkeletonRows rows={8} />
    </div>
  );
}

/** Recent runs that got values of the project, newest first. */
export function RunsScreen({ project }: { project: ProjectDetail }) {
  if (project.runs.length === 0) {
    return (
      <div className="min-h-0 flex-1 overflow-y-auto panel">
        <EmptyState icon="terminal" title="No runs yet" />
      </div>
    );
  }

  return (
    <div
      onKeyDown={moveBetweenRows}
      className="@container min-h-0 flex-1 overflow-y-auto panel p-1.5"
    >
      {project.runs.map((run, index) => (
        <Run key={`${run.at} ${index}`} run={run} />
      ))}
    </div>
  );
}

function Run({ run }: { run: RunRecord }) {
  const [open, setOpen] = useState(false);
  const command = visibleCommand(run.command);

  return (
    <div className={`rounded-md ${open ? "bg-raised" : "hover:bg-hover"}`}>
      <button
        type="button"
        data-row
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="grid min-h-row w-full grid-cols-[1rem_6rem_5.5rem_minmax(0,1fr)] items-center gap-3 rounded-md px-3 text-left -outline-offset-2! @min-[800px]:grid-cols-[1rem_6rem_6rem_minmax(0,3fr)_minmax(0,2fr)_5rem]"
      >
        <Icon name={open ? "chevron-down" : "chevron-right"} size={14} className="text-muted" />
        <span className="truncate text-sm text-muted">
          <RelativeTime at={run.at} />
        </span>
        <span className="min-w-0">
          <span className="block truncate text-sm text-soft" title={run.stage}>
            {run.stage}
          </span>
        </span>
        <span className="truncate font-mono text-sm">{command}</span>
        <span className="hidden truncate text-sm text-muted @min-[800px]:block">
          {visibleText(run.folder)}
        </span>
        <span className="hidden text-right text-sm text-muted tabular-nums @min-[800px]:block">
          {count(run.keys.length, "key")}
        </span>
      </button>
      {open && (
        <dl className="grid grid-cols-[6rem_minmax(0,1fr)] gap-x-3 gap-y-2 px-3 pt-1 pb-3 pl-10">
          <dt className="text-sm text-muted">Command</dt>
          <dd className="max-h-60 overflow-y-auto font-mono text-sm break-all whitespace-pre-wrap select-text">
            {command}
          </dd>
          <dt className="text-sm text-muted">Folder</dt>
          <dd className="text-sm break-all select-text">{visibleText(run.folder)}</dd>
          <dt className="text-sm text-muted">Keys</dt>
          <dd className="flex flex-wrap gap-1.5">
            {run.keys.map((key) => (
              <Badge key={key}>
                <span className="max-w-60 truncate font-mono">{visibleText(key)}</span>
              </Badge>
            ))}
          </dd>
        </dl>
      )}
    </div>
  );
}
