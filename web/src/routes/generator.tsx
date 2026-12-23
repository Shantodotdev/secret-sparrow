import { createFileRoute } from "@tanstack/react-router";
import { Page } from "../components/page";
import { PageHeader } from "../components/page-header";
import { SkeletonPanel } from "../components/skeleton";

export const Route = createFileRoute("/generator")({
  component: Generator,
  staticData: { section: "generator" },
});

function Generator() {
  return (
    <Page>
      <PageHeader title="Generator" />
      <SkeletonPanel />
    </Page>
  );
}
