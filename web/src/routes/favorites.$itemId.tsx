import { createFileRoute } from "@tanstack/react-router";
import { SkeletonFields } from "../components/skeleton";

export const Route = createFileRoute("/favorites/$itemId")({
  component: () => (
    <div className="p-5">
      <SkeletonFields />
    </div>
  ),
  staticData: { section: "favorites" },
});
