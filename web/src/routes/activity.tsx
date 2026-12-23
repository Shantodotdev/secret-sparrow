import { createFileRoute } from "@tanstack/react-router";
import { Page } from "../components/page";
import { PageHeader } from "../components/page-header";
import { SkeletonPanel } from "../components/skeleton";

export const Route = createFileRoute("/activity")({
  component: Activity,
  staticData: { section: "activity" },
});

function Activity() {
  return (
    <Page>
      <PageHeader title="Activity" />
      <SkeletonPanel />
    </Page>
  );
}
