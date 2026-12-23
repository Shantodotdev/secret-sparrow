import { useQuery } from "@tanstack/react-query";
import { createFileRoute, Outlet } from "@tanstack/react-router";
import { EmptyState } from "../components/empty-state";
import { ErrorState } from "../components/error-state";
import { Page } from "../components/page";
import { PageHeader } from "../components/page-header";
import { Bone } from "../components/skeleton";
import { Tabs, type Tab } from "../components/tabs";
import { projectsQuery } from "../lib/queries";

export const Route = createFileRoute("/projects/$projectId")({
  component: Project,
  staticData: { section: "project" },
});

function Project() {
  const { projectId } = Route.useParams();
  const projects = useQuery(projectsQuery);
  const project = projects.data?.find((entry) => entry.id === projectId);

  if (projects.isError)
    return <ErrorState error={projects.error} onRetry={() => void projects.refetch()} />;
  if (projects.data && !project) return <EmptyState icon="folder" title="Project not found" />;

  const params = { projectId };
  const tabs: Tab[] = [
    ...(project?.stages ?? []).map((stage) => ({
      label: stage.name,
      to: "/projects/$projectId/stages/$stage" as const,
      params: { projectId, stage: stage.name },
      count: stage.keys,
    })),
    { label: "Compare", to: "/projects/$projectId/compare", params },
    { label: "Runs", to: "/projects/$projectId/runs", params },
    { label: "Settings", to: "/projects/$projectId/settings", params },
  ];

  return (
    <Page>
      {project ? <PageHeader title={project.name} /> : <Bone className="h-10 w-72" />}
      <Tabs label="Project" tabs={tabs} />
      <Outlet />
    </Page>
  );
}
