import { createFileRoute } from "@tanstack/react-router";
import { BackupSettings } from "../components/settings/backup";

export const Route = createFileRoute("/settings/backup")({
  component: BackupSettings,
  staticData: { section: "settings" },
});
