import { Outlet, useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import { useStatus } from "../../lib/agent-state";
import { SYSTEM_PAGES, VAULT_PAGES, type Destination } from "../../lib/nav";
import { modalStack } from "../../lib/modal-stack";
import { useShortcut } from "../../lib/shortcut-registry";
import { closeDialog, openDialog, shellDialog } from "../../lib/ui-state";
import { useCommand } from "../../lib/use-command";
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

/** Opens the approval dialog each time the number of waiting requests goes up. */
function Approvals() {
  const { waiting } = useStatus();
  const [seen, setSeen] = useState(0);
  const [open, setOpen] = useState(false);

  if (waiting !== seen) {
    setSeen(waiting);
    if (waiting > seen) setOpen(true);
    else if (waiting === 0) setOpen(false);
  }

  return <ApprovalHost open={open} onClose={() => setOpen(false)} />;
}

/** The app once the vault is open: sidebar, screen and the dialogs every screen shares. */
export function Shell() {
  const dialog = shellDialog.use();
  const lock = useCommand("lock");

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
      <Approvals />
      <UnlockDialog />
    </div>
  );
}
