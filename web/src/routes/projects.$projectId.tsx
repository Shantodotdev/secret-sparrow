import { createFileRoute, Outlet } from "@tanstack/react-router";
import { ProjectFrame } from "../components/projects/project-frame";

export const Route = createFileRoute("/projects/$projectId")({
  component: Project,
  staticData: { section: "project" },
});

function Project() {
  const { projectId } = Route.useParams();

  return (
    <ProjectFrame projectId={projectId}>
      <Outlet />
    </ProjectFrame>
  );
}
