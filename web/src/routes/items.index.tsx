import { createFileRoute } from "@tanstack/react-router";
import { EmptyState } from "../components/empty-state";

export const Route = createFileRoute("/items/")({
  component: () => <EmptyState icon="key-round" title="Choose an item" />,
  staticData: { section: "items" },
});
