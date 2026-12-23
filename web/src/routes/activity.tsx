import { createFileRoute } from "@tanstack/react-router";
import { ActivityScreen } from "../components/activity/activity-screen";

export const Route = createFileRoute("/activity")({
  component: ActivityScreen,
  staticData: { section: "activity" },
});
