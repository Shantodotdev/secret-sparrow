import { createFileRoute } from "@tanstack/react-router";
import { ProjectData } from "../components/projects/project-data";
import { RunsScreen, RunsSkeleton } from "../components/projects/runs-screen";

export const Route = createFileRoute("/projects/$projectId/runs")({
  component: Runs,
  staticData: { section: "project" },
});

function Runs() {
  const { projectId } = Route.useParams();

  return (
    <ProjectData projectId={projectId} skeleton={<RunsSkeleton />}>
      {(project) => <RunsScreen key={projectId} project={project} />}
    </ProjectData>
  );
}
