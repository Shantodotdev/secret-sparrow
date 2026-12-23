import { Link, Outlet, type LinkProps } from "@tanstack/react-router";
import { Page } from "../page";
import { PageHeader } from "../page-header";

const SECTIONS: { label: string; to: LinkProps["to"] }[] = [
  { label: "Security", to: "/settings/security" },
  { label: "Backup", to: "/settings/backup" },
  { label: "Import and export", to: "/settings/transfer" },
  { label: "Agents", to: "/settings/agents" },
  { label: "App", to: "/settings/appearance" },
  { label: "About", to: "/settings/about" },
];

/** A list of sections beside the chosen one, or above it on a narrow window. */
export function SettingsLayout() {
  return (
    <Page fill>
      <PageHeader title="Settings" />
      <div className="flex min-h-0 flex-1 flex-col gap-3 md:flex-row md:gap-6">
        <nav
          aria-label="Settings"
          className="flex shrink-0 gap-1 overflow-x-auto p-0.5 md:w-44 md:flex-col md:overflow-x-visible"
        >
          {SECTIONS.map((section) => (
            <Link
              key={section.label}
              to={section.to}
              className="flex h-nav shrink-0 items-center rounded-md px-3 font-medium whitespace-nowrap text-muted -outline-offset-2! hover:bg-hover hover:text-ink data-[status=active]:bg-selected data-[status=active]:text-ink"
            >
              {section.label}
            </Link>
          ))}
        </nav>
        {/* The padding keeps focus rings from being cut off by the scroll box. */}
        <div className="-m-1 flex min-h-0 max-w-182 min-w-0 flex-1 flex-col gap-4 overflow-y-auto p-1">
          <Outlet />
        </div>
      </div>
    </Page>
  );
}
