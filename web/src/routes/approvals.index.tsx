import { createFileRoute } from "@tanstack/react-router";
import { SkeletonPanel } from "../components/skeleton";

export const Route = createFileRoute("/approvals/")({
  component: () => <SkeletonPanel />,
  staticData: { section: "approvals" },
});
