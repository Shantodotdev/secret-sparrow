import { createFileRoute } from "@tanstack/react-router";
import { ProjectData } from "../components/projects/project-data";
import { SettingsScreen, SettingsSkeleton } from "../components/projects/settings-screen";

export const Route = createFileRoute("/projects/$projectId/settings")({
  component: Settings,
  staticData: { section: "project" },
});

function Settings() {
  const { projectId } = Route.useParams();

  return (
    <ProjectData projectId={projectId} skeleton={<SettingsSkeleton />}>
      {(project) => <SettingsScreen key={projectId} project={project} />}
    </ProjectData>
  );
}
