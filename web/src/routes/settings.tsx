import { createFileRoute, Outlet } from "@tanstack/react-router";
import { Page } from "../components/page";
import { PageHeader } from "../components/page-header";
import { Tabs } from "../components/tabs";

export const Route = createFileRoute("/settings")({
  component: Settings,
  staticData: { section: "settings" },
});

function Settings() {
  return (
    <Page width="readable">
      <PageHeader title="Settings" />
      <Tabs
        label="Settings"
        tabs={[
          { label: "Security", to: "/settings/security" },
          { label: "Backup", to: "/settings/backup" },
          { label: "Import and export", to: "/settings/transfer" },
          { label: "Agents", to: "/settings/agents" },
          { label: "Appearance", to: "/settings/appearance" },
          { label: "About", to: "/settings/about" },
        ]}
      />
      <Outlet />
    </Page>
  );
}
