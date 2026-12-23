import { Outlet, useMatches, useNavigate } from "@tanstack/react-router";
import { SYSTEM_PAGES, VAULT_PAGES, type Destination } from "../../lib/nav";
import { modalStack } from "../../lib/modal-stack";
import { useShortcut } from "../../lib/shortcut-registry";
import { closeDialog, openDialog, shellDialog } from "../../lib/ui-state";
import { useCommand } from "../../lib/use-command";
import { usePresenceSignal } from "../../lib/use-presence-signal";
import { ApprovalHost } from "../approvals/approval-host";
import { CommandPalette } from "../command-palette/command-palette";
import { NewProjectDialog } from "../projects/new-project-dialog";
import { ShortcutList } from "./shortcut-list";
import { Sidebar } from "./sidebar";
import { UnlockDialog } from "./unlock-dialog";

function GoShortcut({ page }: { page: Destination }) {
  const navigate = useNavigate();
  useShortcut({
    keys: page.keys,
    label: page.label,
    group: "Go to",
    run: () => void navigate({ to: page.to }),
  });
  return null;
}

/** The app once the vault is open: sidebar, screen and the dialogs every screen shares. */
export function Shell() {
  const dialog = shellDialog.use();
  const lock = useCommand("lock");
  const section = useMatches({ select: (matches) => matches.at(-1)?.staticData.section });
  usePresenceSignal(section === "items" || section === "favorites" || section === "report");

  useShortcut({
    keys: "mod+k",
    label: "Search and commands",
    group: "General",
    always: true,
    run: () => {
      if (dialog === "palette") closeDialog();
      else if (modalStack.get().length === 0) openDialog("palette");
    },
  });
  useShortcut({
    keys: "mod+l",
    label: "Lock",
    group: "General",
    always: true,
    run: () => void lock.run({}),
  });
  useShortcut({
    keys: "?",
    label: "Keyboard shortcuts",
    group: "General",
    run: () => openDialog("shortcuts"),
  });

  return (
    <div className="flex h-full min-w-0">
      {[...VAULT_PAGES, ...SYSTEM_PAGES].map((page) => (
        <GoShortcut key={page.section} page={page} />
      ))}
      <Sidebar />
      <main className="h-full min-w-0 flex-1">
        <Outlet />
      </main>
      <CommandPalette open={dialog === "palette"} onClose={closeDialog} />
      <ShortcutList open={dialog === "shortcuts"} onClose={closeDialog} />
      <NewProjectDialog open={dialog === "new-project"} onClose={closeDialog} />
      <ApprovalHost />
      <UnlockDialog />
    </div>
  );
}
