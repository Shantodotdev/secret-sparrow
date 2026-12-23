import { createFileRoute } from "@tanstack/react-router";
import { AppSettings } from "../components/settings/app";

export const Route = createFileRoute("/settings/appearance")({
  component: AppSettings,
  staticData: { section: "settings" },
});
