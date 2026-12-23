import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { useStatus } from "../../lib/agent-state";
import { relativeTime } from "../../lib/format";
import { useNow } from "../../lib/hooks";
import { activityQuery, overviewQuery, projectsQuery } from "../../lib/queries";
import { ErrorState } from "../error-state";
import { Icon } from "../icon";
import { Page } from "../page";
import { PageHeader } from "../page-header";
import { SkeletonPanel } from "../skeleton";
import { StatCard } from "../stat-card";
import { backupOverdue } from "./attention";
import { AttentionPanel, ProjectsPanel, RecentPanel, WaitingPanel } from "./panels";
import { GettingStarted } from "./getting-started";

/** A locked number is shown as a lock, never as zero. */
const locked = (
  <span role="img" aria-label="Locked" className="inline-flex h-9 items-center text-muted">
    <Icon name="lock" size={20} />
  </span>
);

function Stats() {
  const status = useStatus();
  const now = useNow();
  const overview = useQuery(overviewQuery).data;
  const projects = useQuery(projectsQuery).data;
  const firstProject = projects?.[0];
  const hidden = !status.personal_open;
  const weak = overview?.weak_passwords;
  const reused = overview?.reused_passwords;

  let passwords: ReactNode;
  if (overview) passwords = weak === null || reused === null ? locked : `${weak} / ${reused}`;

  return (
    <div className="grid shrink-0 grid-cols-2 gap-3.5 split:grid-cols-4">
      <StatCard
        label="Personal items"
        value={overview && (hidden ? locked : overview.items)}
        to="/items"
      />
      <StatCard
        label="Env keys"
        value={overview?.env_keys}
        to={firstProject ? "/projects/$projectId" : undefined}
        params={firstProject ? { projectId: firstProject.id } : undefined}
      />
      <StatCard
        label="Weak / reused passwords"
        value={passwords}
        tone={weak ? "red" : reused ? "yellow" : undefined}
        to="/report"
      />
      <StatCard
        label="Last backup"
        value={
          overview &&
          (overview.last_backup_at === null ? "Never" : relativeTime(overview.last_backup_at, now))
        }
        tone={overview && backupOverdue(overview.last_backup_at, now) ? "yellow" : undefined}
        to="/settings/backup"
      />
    </div>
  );
}

/** The first screen: what there is, what waits and what needs care. */
export function HomeScreen() {
  const { waiting } = useStatus();
  const overview = useQuery(overviewQuery);
  const projects = useQuery(projectsQuery);
  const activity = useInfiniteQuery(activityQuery(50));

  const failed = overview.error ?? projects.error ?? activity.error;
  const data = overview.data;
  const firstUse = data && data.projects === 0 && data.items === 0 && waiting === 0;

  return (
    <Page fill>
      <PageHeader title="Home" />
      {/* The padding keeps focus rings inside the scrolling box. */}
      <div className="-m-1 flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-1">
        {failed ? (
          <ErrorState
            error={failed}
            onRetry={() => {
              void overview.refetch();
              void projects.refetch();
              void activity.refetch();
            }}
          />
        ) : (
          <>
            <Stats />
            {!data || !projects.data || !activity.data ? (
              <div className="grid gap-3.5 split:grid-cols-[2fr_1fr]">
                <SkeletonPanel rows={4} />
                <SkeletonPanel rows={4} />
                <SkeletonPanel rows={6} />
                <SkeletonPanel rows={6} />
              </div>
            ) : firstUse ? (
              <div className="grid items-start gap-3.5 split:grid-cols-[2fr_1fr]">
                <GettingStarted />
                <AttentionPanel overview={data} />
              </div>
            ) : (
              // Two rows like a chart beside its figures; wide windows put the lists side by side.
              <div className="grid flex-1 shrink-0 grid-cols-1 gap-3.5 split:grid-cols-12 split:grid-rows-[auto_minmax(max-content,1fr)] split:content-stretch">
                <WaitingPanel className="split:col-span-8 wide:col-span-4" />
                <AttentionPanel
                  overview={data}
                  className="split:col-span-4 wide:col-span-4 wide:col-start-1 wide:row-start-2"
                />
                <RecentPanel
                  entries={activity.data.pages[0] ?? []}
                  projects={projects.data}
                  className="split:col-span-7 wide:col-span-5 wide:col-start-5 wide:row-span-2 wide:row-start-1"
                />
                <ProjectsPanel
                  entries={activity.data.pages[0] ?? []}
                  projects={projects.data}
                  className="split:col-span-5 wide:col-span-3 wide:col-start-10 wide:row-span-2 wide:row-start-1"
                />
              </div>
            )}
          </>
        )}
      </div>
    </Page>
  );
}
