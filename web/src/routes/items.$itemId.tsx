import { createFileRoute } from "@tanstack/react-router";

// The layout route draws the screen; this only gives the address.
export const Route = createFileRoute("/items/$itemId")({
  component: () => null,
  staticData: { section: "items" },
});
