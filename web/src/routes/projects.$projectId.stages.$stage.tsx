import { createFileRoute } from "@tanstack/react-router";
import { ProjectData } from "../components/projects/project-data";
import { StageScreen, StageSkeleton } from "../components/projects/stage-screen";

export const Route = createFileRoute("/projects/$projectId/stages/$stage")({
  component: Stage,
  staticData: { section: "project" },
  /** `key` is the id of the key shown in the drawer. */
  validateSearch: (search: Record<string, unknown>): { key?: string } =>
    typeof search.key === "string" && /^[0-9a-f]{32}$/.test(search.key) ? { key: search.key } : {},
});

function Stage() {
  const { projectId, stage } = Route.useParams();
  const { key } = Route.useSearch();

  return (
    <ProjectData projectId={projectId} skeleton={<StageSkeleton />}>
      {(project) => (
        <StageScreen key={`${projectId} ${stage}`} project={project} stage={stage} openKey={key} />
      )}
    </ProjectData>
  );
}
