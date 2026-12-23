import { Link } from "@tanstack/react-router";
import { useMemo, useState } from "react";
import type { ProjectDetail } from "../../lib/api";
import { count } from "../../lib/format";
import { EmptyState } from "../empty-state";
import { Icon } from "../icon";
import { SearchInput } from "../search-input";
import { Bone, SkeletonRows } from "../skeleton";
import { Switch } from "../switch";
import { compareRows, type CompareCell } from "./keys";
import { useProjectActions } from "./project-actions";

const NAME_WIDTH = 240;
const STAGE_WIDTH = 140;
const GROUP_COLORS = ["bg-blue", "bg-green", "bg-purple", "bg-yellow", "bg-cyan", "bg-red"];

export function CompareSkeleton() {
  return (
    <>
      <Bone className="h-control w-64 shrink-0 rounded-full" />
      <div className="min-h-0 flex-1 overflow-hidden panel p-1.5">
        <SkeletonRows rows={8} />
      </div>
    </>
  );
}

/** Every key against every stage. A dot of one color marks stages with the same value. */
export function CompareScreen({ project }: { project: ProjectDetail }) {
  const [search, setSearch] = useState("");
  const [onlyDifferences, setOnlyDifferences] = useState(false);
  const actions = useProjectActions();
  const all = useMemo(() => compareRows(project), [project]);
  const wanted = search.trim().toLowerCase();
  const rows = all.filter(
    (row) => (!onlyDifferences || row.differs) && row.name.toLowerCase().includes(wanted),
  );

  return (
    <>
      <div className="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-2">
        <SearchInput label="Search keys" value={search} onChange={setSearch} className="w-64!" />
        <span className="flex items-center gap-2 text-sm">
          <Switch
            label="Only differences"
            checked={onlyDifferences}
            onChange={setOnlyDifferences}
          />
          Only differences
        </span>
        <span className="ml-auto text-sm text-muted tabular-nums">{count(rows.length, "key")}</span>
      </div>

      {rows.length === 0 ? (
        <div className="min-h-0 flex-1 overflow-y-auto panel">
          <EmptyState
            icon={all.length === 0 ? "key" : "compare"}
            title={all.length === 0 ? "No keys yet" : "No matching keys"}
          />
        </div>
      ) : (
        <div className="min-h-0 flex-1 overflow-auto panel">
          <table
            className="w-full table-fixed border-separate border-spacing-0 text-left"
            style={{ minWidth: NAME_WIDTH + project.stages.length * STAGE_WIDTH }}
          >
            <thead>
              <tr>
                <th
                  scope="col"
                  style={{ width: NAME_WIDTH }}
                  className="sticky top-0 left-0 z-20 h-10 border-r border-b border-line bg-raised px-4 section-label"
                >
                  Key
                </th>
                {project.stages.map((stage) => (
                  <th
                    key={stage.name}
                    scope="col"
                    title={stage.name}
                    className="sticky top-0 z-10 h-10 truncate border-b border-line bg-raised px-3 text-sm font-semibold"
                  >
                    {stage.protected && (
                      <Icon name="shield-alert" size={14} className="mr-1.5 inline text-red" />
                    )}
                    {stage.name}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {rows.map((row) => (
                <tr key={row.name} className="group">
                  <th
                    scope="row"
                    title={row.name}
                    className="sticky left-0 h-row truncate border-r border-b border-line bg-panel px-4 font-mono text-sm font-normal group-hover:bg-hover"
                  >
                    {row.name}
                  </th>
                  {row.cells.map((cell, index) => {
                    const stage = project.stages[index]!.name;
                    return (
                      <td key={stage} className="border-b border-line px-1.5 group-hover:bg-hover">
                        {cell ? (
                          <ValueCell project={project.id} cell={cell} />
                        ) : (
                          <button
                            type="button"
                            aria-label={`Add ${row.name} to ${stage}`}
                            className="inline-flex h-control-sm items-center gap-1.5 rounded-md border border-dashed border-line-strong px-2.5 text-xs text-muted hover:border-line-hover hover:text-ink"
                            onClick={() => actions.addKey(stage, row.name)}
                          >
                            <Icon name="plus" size={12} />
                            Add
                          </button>
                        )}
                      </td>
                    );
                  })}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </>
  );
}

function ValueCell({ project, cell }: { project: string; cell: CompareCell }) {
  const { key, group } = cell;
  const same = group === null ? "" : ", same value in another stage";

  return (
    <Link
      to="/projects/$projectId/stages/$stage"
      params={{ projectId: project, stage: key.stage }}
      search={{ key: key.id }}
      aria-label={`${key.name} in ${key.stage}, ${key.fingerprint ?? "short value"}${same}`}
      className="inline-flex h-control-sm items-center gap-2 rounded-md px-1.5 font-mono text-xs text-soft -outline-offset-2! hover:bg-selected hover:text-ink"
    >
      <span
        aria-hidden
        className={`size-2 shrink-0 rounded-full ${group === null ? "border border-line-hover" : GROUP_COLORS[group % GROUP_COLORS.length]}`}
      />
      {key.fingerprint ?? <span className="text-muted">short</span>}
    </Link>
  );
}
