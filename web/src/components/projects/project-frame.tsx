import { useQuery } from "@tanstack/react-query";
import { useLocation, useParams } from "@tanstack/react-router";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { ProjectSummary } from "../../lib/api";
import { useOverflow } from "../../lib/hooks";
import { projectsQuery } from "../../lib/queries";
import { useShortcut } from "../../lib/shortcut-registry";
import { visibleText } from "../../lib/untrusted";
import { Button } from "../button";
import { EmptyState } from "../empty-state";
import { ErrorState } from "../error-state";
import { Page } from "../page";
import { PageHeader } from "../page-header";
import { Bone } from "../skeleton";
import { Tabs, type Tab } from "../tabs";
import { AddKeyDialog } from "./add-key-dialog";
import { CompareSkeleton } from "./compare-screen";
import { ImportDialog } from "./import-dialog";
import { ProjectActionsContext, type ProjectActions } from "./project-actions";
import { RunsSkeleton } from "./runs-screen";
import { SettingsSkeleton } from "./settings-screen";
import { StageSkeleton } from "./stage-screen";

/** The header, tabs and dialogs around the tabs of a project. */
export function ProjectFrame({ projectId, children }: { projectId: string; children: ReactNode }) {
  const projects = useQuery(projectsQuery);
  const project = projects.data?.find((entry) => entry.id === projectId);

  if (project) {
    return (
      <LoadedProject key={project.id} project={project}>
        {children}
      </LoadedProject>
    );
  }

  return (
    <Page fill>
      {projects.isError ? (
        <ErrorState error={projects.error} onRetry={() => void projects.refetch()} />
      ) : projects.data ? (
        <EmptyState icon="folder" title="Project not found" />
      ) : (
        <>
          <Bone className="h-10 w-72 shrink-0" />
          <div className="flex h-10 shrink-0 items-center gap-5 border-b border-line">
            <Bone className="h-3 w-12" />
            <Bone className="h-3 w-16" />
            <Bone className="h-3 w-12" />
          </div>
          <TabSkeleton />
        </>
      )}
    </Page>
  );
}

/** The shape of the tab the address names, while the project itself is still unknown. */
function TabSkeleton() {
  const path = useLocation({ select: (location) => location.pathname });

  if (path.endsWith("/compare")) return <CompareSkeleton />;
  if (path.endsWith("/runs")) return <RunsSkeleton />;
  if (path.endsWith("/settings")) return <SettingsSkeleton />;
  return <StageSkeleton />;
}

function LoadedProject({ project, children }: { project: ProjectSummary; children: ReactNode }) {
  const { stage: current } = useParams({ strict: false });
  const [adding, setAdding] = useState({ open: false, stage: "", name: "" });
  const [importing, setImporting] = useState({ open: false, stage: "" });

  const fallback = current ?? project.stages[0]?.name ?? "";
  const actions = useMemo<ProjectActions>(
    () => ({
      addKey: (stage = fallback, name = "") => setAdding({ open: true, stage, name }),
      importInto: (stage = fallback) => setImporting({ open: true, stage }),
    }),
    [fallback],
  );

  useShortcut({ keys: "n", label: "Add key", group: "This screen", run: () => actions.addKey() });
  useShortcut({
    keys: "i",
    label: "Import keys",
    group: "This screen",
    run: () => actions.importInto(),
  });

  return (
    <ProjectActionsContext value={actions}>
      <Page fill>
        <PageHeader
          title={visibleText(project.name)}
          actions={
            <>
              <Button icon="upload" onClick={() => actions.importInto()}>
                Import
              </Button>
              <Button variant="primary" icon="plus" onClick={() => actions.addKey()}>
                Add key
              </Button>
            </>
          }
        />
        <ProjectTabs project={project} />
        <div className="flex min-h-0 flex-1 flex-col gap-4">{children}</div>
      </Page>

      <AddKeyDialog
        project={project}
        {...adding}
        onClose={() => setAdding((state) => ({ ...state, open: false }))}
      />
      <ImportDialog
        project={project}
        {...importing}
        onClose={() => setImporting((state) => ({ ...state, open: false }))}
      />
    </ProjectActionsContext>
  );
}

/** Stage tabs scroll when they do not fit; the other tabs always stay in view. */
function ProjectTabs({ project }: { project: ProjectSummary }) {
  const projectId = project.id;
  const params = { projectId };
  const stages = useRef<HTMLElement>(null);
  const hidden = useOverflow(() => stages.current, "x");
  const path = useLocation({ select: (location) => location.pathname });

  useEffect(() => {
    stages.current
      ?.querySelector("[data-status=active]")
      ?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [path]);

  const stageTabs: Tab[] = project.stages.map((stage) => ({
    label: stage.name,
    to: "/projects/$projectId/stages/$stage",
    params: { projectId, stage: stage.name },
    count: stage.keys,
  }));
  const otherTabs: Tab[] = [
    { label: "Compare", to: "/projects/$projectId/compare", params },
    { label: "Runs", to: "/projects/$projectId/runs", params },
    { label: "Settings", to: "/projects/$projectId/settings", params },
  ];

  return (
    <div className="flex shrink-0">
      <div className="relative min-w-0 flex-1">
        <Tabs ref={stages} label="Stages" tabs={stageTabs} />
        {hidden.before && (
          <div
            aria-hidden
            className="pointer-events-none absolute top-0 bottom-px left-0 w-8 bg-linear-to-r from-page to-transparent"
          />
        )}
        {hidden.after && (
          <div
            aria-hidden
            className="pointer-events-none absolute top-0 right-0 bottom-px w-8 bg-linear-to-l from-page to-transparent"
          />
        )}
      </div>
      <div className="shrink-0 *:pl-5">
        <Tabs label="Project" tabs={otherTabs} />
      </div>
    </div>
  );
}
