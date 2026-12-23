import { useMatches } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { useStatus } from "../../lib/agent-state";
import { useMediaQuery } from "../../lib/hooks";
import { SYSTEM_PAGES, VAULT_PAGES, type Destination } from "../../lib/nav";
import { openDialog } from "../../lib/ui-state";
import { useCommand } from "../../lib/use-command";
import { Button } from "../button";
import { Logo } from "../logo";
import { NavItem } from "./nav-item";
import { ProjectNav } from "./project-nav";

function Group({
  label,
  rail,
  action,
  children,
}: {
  label: string;
  rail: boolean;
  action?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div role="group" aria-label={label} className="flex flex-col gap-0.5">
      {rail ? (
        <div aria-hidden className="mx-3 mb-1.5 border-t border-line" />
      ) : (
        <div className="mb-1 flex h-7 items-center justify-between pl-3">
          <span className="section-label">{label}</span>
          {action}
        </div>
      )}
      {children}
    </div>
  );
}

/** The main navigation. Below 1100px it is a rail of icons. */
export function Sidebar() {
  const rail = !useMediaQuery("(min-width: 1100px)");
  const section = useMatches({ select: (matches) => matches.at(-1)?.staticData.section });
  const { waiting } = useStatus();
  const lock = useCommand("lock");

  const item = (page: Destination, badge?: number) => (
    <NavItem
      key={page.section}
      rail={rail}
      label={page.label}
      icon={page.icon}
      color={page.color}
      active={section === page.section}
      badge={badge}
      link={{ to: page.to }}
    />
  );

  return (
    <aside
      // Short windows get tighter rows, so that the projects keep some room.
      className={`flex h-full shrink-0 flex-col border-r border-line bg-sidebar [@media(max-height:560px)]:pt-2 [@media(max-height:560px)]:pb-2 [@media(max-height:560px)]:[--spacing-nav:30px] ${rail ? "w-rail px-2 pt-4 pb-3" : "w-sidebar px-3 pt-6 pb-3"}`}
    >
      <Logo
        size={rail ? 36 : 56}
        className="shrink-0 self-center [@media(max-height:560px)]:size-8"
      />

      <nav
        aria-label="Main"
        className={`mt-5 flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto [@media(max-height:560px)]:mt-2 [@media(max-height:560px)]:gap-2 ${rail ? "scrollbar-none" : "-mr-1.5 pr-1.5"}`}
      >
        <Group label="Vault" rail={rail}>
          {VAULT_PAGES.map((page) => item(page))}
        </Group>
        <Group
          label="Projects"
          rail={rail}
          action={
            <Button
              variant="ghost"
              size="sm"
              iconOnly
              icon="plus"
              label="New project"
              onClick={() => openDialog("new-project")}
            />
          }
        >
          <ProjectNav rail={rail} />
          {rail && (
            <NavItem
              rail
              label="New project"
              icon="plus"
              color="text-muted"
              onClick={() => openDialog("new-project")}
            />
          )}
        </Group>
      </nav>

      <div className={`mt-2 flex shrink-0 flex-col ${rail ? "" : "border-t border-line pt-2"}`}>
        <Group label="System" rail={rail}>
          {SYSTEM_PAGES.map((page) =>
            item(page, page.section === "approvals" ? waiting : undefined),
          )}
          <NavItem
            rail={rail}
            label="Lock"
            icon="lock"
            color="text-red"
            hint="Ctrl L"
            onClick={() => void lock.run({})}
          />
        </Group>
      </div>
    </aside>
  );
}
