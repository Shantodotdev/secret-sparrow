import { createFileRoute } from "@tanstack/react-router";
import { SkeletonPanel } from "../components/skeleton";

export const Route = createFileRoute("/approvals/rules")({
  component: () => <SkeletonPanel />,
  staticData: { section: "approvals" },
});
