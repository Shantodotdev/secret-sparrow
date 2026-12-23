import { createFileRoute } from "@tanstack/react-router";

// The layout route draws the screen; this only gives the address.
export const Route = createFileRoute("/favorites/")({
  component: () => null,
  staticData: { section: "favorites" },
});
