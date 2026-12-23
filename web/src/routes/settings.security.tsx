import { createFileRoute } from "@tanstack/react-router";
import { SecuritySettings } from "../components/settings/security";

export const Route = createFileRoute("/settings/security")({
  component: SecuritySettings,
  staticData: { section: "settings" },
});
