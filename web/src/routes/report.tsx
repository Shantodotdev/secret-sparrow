import { createFileRoute } from "@tanstack/react-router";
import { ReportScreen } from "../components/report/report-screen";

export const Route = createFileRoute("/report")({
  component: ReportScreen,
  staticData: { section: "report" },
});
