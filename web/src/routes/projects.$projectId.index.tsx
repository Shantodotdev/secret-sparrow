import { useQuery } from "@tanstack/react-query";
import { createFileRoute, Navigate } from "@tanstack/react-router";
import { StageSkeleton } from "../components/projects/stage-screen";
import { projectsQuery } from "../lib/queries";

export const Route = createFileRoute("/projects/$projectId/")({
  component: FirstStage,
  staticData: { section: "project" },
});

/** A project opens on its first stage. */
function FirstStage() {
  const { projectId } = Route.useParams();
  const projects = useQuery(projectsQuery);
  const stage = projects.data?.find((entry) => entry.id === projectId)?.stages[0];
  if (!stage) return <StageSkeleton />;

  return (
    <Navigate
      to="/projects/$projectId/stages/$stage"
      params={{ projectId, stage: stage.name }}
      replace
    />
  );
}
