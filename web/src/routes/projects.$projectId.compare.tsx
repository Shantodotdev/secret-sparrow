import { createFileRoute } from "@tanstack/react-router";
import { SkeletonPanel } from "../components/skeleton";

export const Route = createFileRoute("/projects/$projectId/compare")({
  component: () => <SkeletonPanel rows={8} />,
  staticData: { section: "project" },
});
