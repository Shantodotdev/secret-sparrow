import { createFileRoute } from "@tanstack/react-router";
import { AgentSettings } from "../components/settings/agents";

export const Route = createFileRoute("/settings/agents")({
  component: AgentSettings,
  staticData: { section: "settings" },
});
