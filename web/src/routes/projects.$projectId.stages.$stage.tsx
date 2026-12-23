import { createFileRoute } from "@tanstack/react-router";
import { SkeletonPanel } from "../components/skeleton";

export const Route = createFileRoute("/projects/$projectId/stages/$stage")({
  component: () => <SkeletonPanel rows={8} />,
  staticData: { section: "project" },
});
