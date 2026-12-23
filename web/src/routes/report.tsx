import { createFileRoute } from "@tanstack/react-router";
import { Page } from "../components/page";
import { PageHeader } from "../components/page-header";
import { SkeletonPanel } from "../components/skeleton";

export const Route = createFileRoute("/report")({
  component: Report,
  staticData: { section: "report" },
});

function Report() {
  return (
    <Page>
      <PageHeader title="Security report" />
      <SkeletonPanel />
    </Page>
  );
}
