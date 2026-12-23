import { createFileRoute } from "@tanstack/react-router";
import { TransferSettings } from "../components/settings/transfer";

export const Route = createFileRoute("/settings/transfer")({
  component: TransferSettings,
  staticData: { section: "settings" },
});
