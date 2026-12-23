import { createFileRoute, Outlet } from "@tanstack/react-router";
import { Page } from "../components/page";
import { PageHeader } from "../components/page-header";
import { Tabs } from "../components/tabs";
import { useStatus } from "../lib/agent-state";

export const Route = createFileRoute("/approvals")({
  component: Approvals,
  staticData: { section: "approvals" },
});

function Approvals() {
  const { waiting } = useStatus();

  return (
    <Page>
      <PageHeader title="Approvals" />
      <Tabs
        label="Approvals"
        tabs={[
          { label: "Waiting", to: "/approvals", count: waiting, exact: true },
          { label: "Rules", to: "/approvals/rules" },
        ]}
      />
      <Outlet />
    </Page>
  );
}
