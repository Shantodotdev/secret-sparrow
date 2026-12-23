import { createFileRoute } from "@tanstack/react-router";
import { Page } from "../components/page";
import { PageHeader } from "../components/page-header";
import { SkeletonCards, SkeletonPanel } from "../components/skeleton";

export const Route = createFileRoute("/")({
  component: Home,
  staticData: { section: "home" },
});

function Home() {
  return (
    <Page>
      <PageHeader title="Home" />
      <SkeletonCards />
      <div className="grid grid-cols-2 gap-3.5 max-split:grid-cols-1">
        <SkeletonPanel />
        <SkeletonPanel />
      </div>
    </Page>
  );
}
