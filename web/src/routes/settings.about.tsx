import { createFileRoute } from "@tanstack/react-router";
import { AboutSettings } from "../components/settings/about";

export const Route = createFileRoute("/settings/about")({
  component: AboutSettings,
  staticData: { section: "settings" },
});
