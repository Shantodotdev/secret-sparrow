import { useQuery } from "@tanstack/react-query";
import { useNow } from "../../lib/hooks";
import { moveBetweenRows } from "../../lib/focus";
import { approvalsQuery } from "../../lib/queries";
import { visibleText } from "../../lib/untrusted";
import { EmptyState } from "../empty-state";
import { ErrorState } from "../error-state";
import { Icon } from "../icon";
import { RelativeTime } from "../relative-time";
import { SkeletonPanel } from "../skeleton";
import { openApproval } from "./open-request";
import { pendingApprovals } from "./queue";
import { StageLabel } from "./stage-label";
import { approvalTitle, shortCommand } from "./wording";

/** Requests that wait for an answer, oldest first. A row opens the dialog. */
export function WaitingList() {
  const { data, error, refetch } = useQuery(approvalsQuery);
  const now = useNow(1000);

  if (error) return <ErrorState error={error} onRetry={() => void refetch()} />;
  if (!data) return <SkeletonPanel rows={3} />;

  const pending = pendingApprovals(data, new Set(), now);
  if (pending.length === 0) {
    return (
      <div className="panel">
        <EmptyState icon="check-circle" title="Nothing is waiting" />
      </div>
    );
  }

  return (
    <ul className="grid grid-cols-1 gap-2.5" onKeyDown={moveBetweenRows}>
      {pending.map((approval) => (
        <li key={approval.id}>
          <button
            type="button"
            data-row
            onClick={() => openApproval(approval.id)}
            className="flex w-full min-w-0 items-center gap-4 panel px-4.5 py-3.5 text-left transition-colors hover:border-line-hover hover:bg-hover"
          >
            <span className="min-w-0 flex-1">
              <span className="flex flex-wrap items-center gap-x-2.5 gap-y-1">
                <span className="font-semibold">{approvalTitle(approval)}</span>
                <span className="max-w-full truncate text-soft">
                  {visibleText(approval.project_name)}
                </span>
                <StageLabel stage={approval.stage} protected={approval.protected} />
              </span>
              {"run" in approval.kind && (
                <span className="mt-1.5 line-clamp-2 font-mono text-sm wrap-anywhere text-soft">
                  {shortCommand(approval.kind.run.command)}
                </span>
              )}
              <span className="mt-1.5 block truncate text-sm text-muted">
                Asked <RelativeTime at={approval.asked_at} /> in {visibleText(approval.folder)}
              </span>
            </span>
            <Icon name="chevron-right" className="text-muted" />
          </button>
        </li>
      ))}
    </ul>
  );
}
