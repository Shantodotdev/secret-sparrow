import { createFileRoute } from "@tanstack/react-router";
import { EmptyState } from "../components/empty-state";
import { Gallery } from "../components/gallery/gallery";

export const Route = createFileRoute("/gallery")({
  // Only the mock build has the gallery; a release drops it.
  component:
    import.meta.env.MODE === "mock"
      ? Gallery
      : () => <EmptyState icon="search" title="Page not found" />,
});
