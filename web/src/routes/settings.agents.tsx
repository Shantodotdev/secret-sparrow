import { createFileRoute } from "@tanstack/react-router";
import { SkeletonPanel } from "../components/skeleton";

export const Route = createFileRoute("/settings/agents")({
  component: () => <SkeletonPanel rows={4} />,
  staticData: { section: "settings" },
});
