import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import type { ActivityEntry, Overview, ProjectSummary } from "../../lib/api";
import { moveBetweenRows } from "../../lib/focus";
import { count } from "../../lib/format";
import { useNow } from "../../lib/hooks";
import { approvalsQuery } from "../../lib/queries";
import { visibleText } from "../../lib/untrusted";
import { EventIcon } from "../activity/entry-row";
import { sentence } from "../activity/sentence";
import { openApproval } from "../approvals/open-request";
import { pendingApprovals } from "../approvals/queue";
import { StageLabel } from "../approvals/stage-label";
import { approvalTitle } from "../approvals/wording";
import { Badge, TONES } from "../badge";
import { EmptyState } from "../empty-state";
import { Icon } from "../icon";
import { ListRow } from "../list-row";
import { Panel } from "../panel";
import { RelativeTime } from "../relative-time";
import { SkeletonRows } from "../skeleton";
import { concerns } from "./attention";

const RECENT = 8;

const viewAll = (to: "/approvals" | "/activity") => (
  <Link to={to} className="shrink-0 rounded-sm text-sm text-link hover:underline">
    View all
  </Link>
);

export function WaitingPanel({ className }: { className: string }) {
  const { data, error } = useQuery(approvalsQuery);
  const now = useNow(1000);
  const pending = pendingApprovals(data ?? [], new Set(), now);

  return (
    <Panel title="Waiting approvals" action={viewAll("/approvals")} flush className={className}>
      {!data && !error ? (
        <SkeletonRows rows={2} />
      ) : pending.length === 0 ? (
        <p className="grid h-full min-h-22 place-items-center px-4 text-sm text-muted">
          Nothing is waiting
        </p>
      ) : (
        <div className="px-1.5" onKeyDown={moveBetweenRows}>
          {pending.map((approval) => (
            <ListRow
              key={approval.id}
              label={`${approvalTitle(approval)} for ${visibleText(approval.project_name)}`}
              onClick={() => openApproval(approval.id)}
              leading={<Icon name="clock" className="text-yellow" />}
              title={approvalTitle(approval)}
              detail={visibleText(approval.project_name)}
              meta={<StageLabel stage={approval.stage} protected={approval.protected} />}
            />
          ))}
        </div>
      )}
    </Panel>
  );
}

export function AttentionPanel({
  overview,
  className,
}: {
  overview: Overview;
  className?: string;
}) {
  const now = useNow();
  const list = concerns(overview, now);

  return (
    <Panel title="Needs attention" flush className={className}>
      {list.length === 0 ? (
        <EmptyState icon="shield-check" title="All good" className="min-h-30!" />
      ) : (
        <ul className="px-1.5">
          {list.map((concern) => (
            <li key={concern.id}>
              <Link
                to={concern.to}
                className="flex min-h-row items-center gap-3 rounded-md px-3 py-1.5 -outline-offset-2! hover:bg-hover"
              >
                <span
                  className={`grid size-6 shrink-0 place-items-center rounded-full ${TONES[concern.tone]}`}
                >
                  <Icon name={concern.id === "locked" ? "lock" : "warning"} size={13} />
                </span>
                <span className="min-w-0 flex-1">{concern.text}</span>
                <Icon name="chevron-right" className="text-muted" />
              </Link>
            </li>
          ))}
        </ul>
      )}
    </Panel>
  );
}

type ListsProps = { entries: ActivityEntry[]; projects: ProjectSummary[]; className: string };

export function RecentPanel({ entries, projects, className }: ListsProps) {
  const names = new Map(projects.map((project) => [project.id, visibleText(project.name)]));

  return (
    <Panel title="Recent activity" action={viewAll("/activity")} flush className={className}>
      {entries.length === 0 ? (
        <EmptyState icon="activity" title="Nothing has happened yet" />
      ) : (
        <ul className="px-1.5">
          {entries.slice(0, RECENT).map((entry) => {
            const text = sentence(entry, names.get(entry.project ?? "") ?? null);

            return (
              <li key={entry.id} className="flex h-row items-center gap-3 px-3">
                <EventIcon event={entry.event} />
                <span className="min-w-0 flex-1 truncate" title={text}>
                  {text}
                </span>
                <span className="shrink-0 text-sm text-muted">
                  <RelativeTime at={entry.at} />
                </span>
              </li>
            );
          })}
        </ul>
      )}
    </Panel>
  );
}

export function ProjectsPanel({ entries, projects, className }: ListsProps) {
  return (
    <Panel title="Projects" flush className={className}>
      {projects.length === 0 ? (
        <EmptyState icon="folder" title="No projects yet" />
      ) : (
        <div className="px-1.5" onKeyDown={moveBetweenRows}>
          {projects.map((project) => {
            const keys = project.stages.reduce((total, stage) => total + stage.keys, 0);
            const run = entries.find(
              (entry) => entry.event === "run_allowed" && entry.project === project.id,
            );

            return (
              <ListRow
                key={project.id}
                label={visibleText(project.name)}
                link={{ to: "/projects/$projectId", params: { projectId: project.id } }}
                leading={<Icon name="folder" className="text-blue" />}
                title={visibleText(project.name)}
                meta={
                  <>
                    {run && (
                      <span className="max-wide:hidden">
                        Ran <RelativeTime at={run.at} />
                      </span>
                    )}
                    <Badge>{count(keys, "key")}</Badge>
                  </>
                }
              />
            );
          })}
        </div>
      )}
    </Panel>
  );
}
