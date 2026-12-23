import { createFileRoute } from "@tanstack/react-router";
import { RuleList } from "../components/approvals/rule-list";

export const Route = createFileRoute("/approvals/rules")({
  component: RuleList,
  staticData: { section: "approvals" },
});
