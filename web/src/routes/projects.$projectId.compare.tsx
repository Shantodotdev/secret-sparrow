import { createFileRoute } from "@tanstack/react-router";
import { ProjectData } from "../components/projects/project-data";
import { CompareScreen, CompareSkeleton } from "../components/projects/compare-screen";

export const Route = createFileRoute("/projects/$projectId/compare")({
  component: Compare,
  staticData: { section: "project" },
});

function Compare() {
  const { projectId } = Route.useParams();

  return (
    <ProjectData projectId={projectId} skeleton={<CompareSkeleton />}>
      {(project) => <CompareScreen key={projectId} project={project} />}
    </ProjectData>
  );
}
