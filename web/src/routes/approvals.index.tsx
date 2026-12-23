import { createFileRoute } from "@tanstack/react-router";
import { WaitingList } from "../components/approvals/waiting-list";

export const Route = createFileRoute("/approvals/")({
  component: WaitingList,
  staticData: { section: "approvals" },
});
