import { createFileRoute } from "@tanstack/react-router";
import { SkeletonPanel } from "../components/skeleton";

export const Route = createFileRoute("/settings/transfer")({
  component: () => <SkeletonPanel rows={4} />,
  staticData: { section: "settings" },
});
