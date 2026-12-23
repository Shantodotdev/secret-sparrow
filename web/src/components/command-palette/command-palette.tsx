import { useQuery } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { useState, type KeyboardEvent } from "react";
import { useStatus } from "../../lib/agent-state";
import { wrapIndex } from "../../lib/focus";
import { SYSTEM_PAGES, VAULT_PAGES } from "../../lib/nav";
import { itemsQuery, projectsQuery } from "../../lib/queries";
import { shortcutKeys } from "../../lib/shortcuts";
import { openDialog } from "../../lib/ui-state";
import { useCommand } from "../../lib/use-command";
import { EmptyState } from "../empty-state";
import { Icon } from "../icon";
import { Modal } from "../modal";
import { itemEntries, projectEntries, search, type Entry } from "./entries";

type CommandPaletteProps = { open: boolean; onClose: () => void };

/** Ctrl+K: projects, stages, items and actions in one search. */
export function CommandPalette({ open, onClose }: CommandPaletteProps) {
  return (
    <Modal open={open} onClose={onClose} title="Search and commands" hideHeader size="lg">
      <Search key={String(open)} onClose={onClose} />
    </Modal>
  );
}

function Search({ onClose }: { onClose: () => void }) {
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const entries = useEntries(onClose);
  const found = search(entries, query);
  const grouped = query.trim() === "";

  const move = (index: number) => {
    setActive(index);
    document.getElementById(`palette-${index}`)?.scrollIntoView({ block: "nearest" });
  };
  const keyDown = (event: KeyboardEvent) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      move(wrapIndex(active, event.key === "ArrowDown" ? 1 : -1, found.length));
    } else if (event.key === "Enter") {
      event.preventDefault();
      found[active]?.run();
    }
  };

  return (
    <div className="flex h-[min(420px,60vh)] flex-col">
      <div className="flex h-13 shrink-0 items-center gap-3 border-b border-line px-4">
        <Icon name="search" size={18} className="text-muted" />
        <input
          data-autofocus
          role="combobox"
          aria-label="Search and commands"
          aria-expanded
          aria-controls="palette-list"
          aria-activedescendant={found[active] ? `palette-${active}` : undefined}
          placeholder="Search projects, items and actions"
          autoComplete="off"
          spellCheck={false}
          value={query}
          onChange={(event) => {
            setQuery(event.target.value);
            move(0);
          }}
          onKeyDown={keyDown}
          className="h-full min-w-0 flex-1 bg-transparent outline-none"
        />
      </div>
      <div
        id="palette-list"
        role="listbox"
        aria-label="Results"
        className="min-h-0 flex-1 overflow-y-auto p-2"
      >
        {found.length === 0 && <EmptyState icon="search" title="Nothing found" />}
        {found.map((entry, index) => (
          <div key={entry.id}>
            {grouped && entry.group !== found[index - 1]?.group && (
              <p className="px-2.5 pt-2.5 pb-1.5 section-label">{entry.group}</p>
            )}
            <div
              id={`palette-${index}`}
              role="option"
              aria-selected={index === active}
              onPointerMove={() => setActive(index)}
              onPointerDown={(event) => event.preventDefault()}
              onClick={entry.run}
              className={`flex h-10 cursor-pointer items-center gap-3 rounded-md px-2.5 ${index === active ? "bg-selected" : ""}`}
            >
              <Icon name={entry.icon} className={entry.color} />
              <span className="min-w-0 shrink truncate">{entry.label}</span>
              {entry.detail && (
                <span className="min-w-0 flex-1 truncate text-sm text-muted">{entry.detail}</span>
              )}
              <span className="ml-auto shrink-0 text-xs text-muted">
                {entry.shortcut
                  ? shortcutKeys(entry.shortcut).join(" ")
                  : grouped
                    ? ""
                    : entry.group}
              </span>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

function useEntries(close: () => void): Entry[] {
  const navigate = useNavigate();
  const status = useStatus();
  const projects = useQuery(projectsQuery);
  const items = useQuery({ ...itemsQuery, enabled: status.personal_open });
  const lock = useCommand("lock");
  const backUp = useCommand("back_up_now", {
    onDone: () => void navigate({ to: "/settings/backup" }),
    onError: (error) => {
      // Without a folder yet, the backup page is where to choose one.
      if (error.code !== "invalid") return false;
      void navigate({ to: "/settings/backup" });
      return true;
    },
  });

  // Each entry closes the palette and then does its thing.
  const then = (action: () => unknown) => () => {
    close();
    action();
  };

  const actions: Entry[] = [
    {
      id: "lock",
      group: "Actions",
      label: "Lock",
      icon: "lock",
      color: "text-red",
      shortcut: "mod+l",
      run: then(() => lock.run({})),
    },
    {
      id: "new-login",
      group: "Actions",
      label: "New login",
      icon: "plus",
      color: "text-green",
      run: then(() => navigate({ to: "/items", search: { new: "login" } })),
    },
    {
      id: "new-project",
      group: "Actions",
      label: "New project",
      icon: "folder",
      color: "text-blue",
      run: () => openDialog("new-project"),
    },
    {
      id: "generate",
      group: "Actions",
      label: "Generate password",
      icon: "wand",
      color: "text-purple",
      run: then(() => navigate({ to: "/generator" })),
    },
    {
      id: "backup",
      group: "Actions",
      label: "Back up now",
      icon: "archive",
      color: "text-cyan",
      run: then(() => backUp.run({ folder: null })),
    },
  ];
  const pages: Entry[] = [...VAULT_PAGES, ...SYSTEM_PAGES].map((page) => ({
    id: `page:${page.section}`,
    group: "Go to",
    label: page.label,
    icon: page.icon,
    color: page.color,
    shortcut: page.keys,
    run: then(() => navigate({ to: page.to })),
  }));

  return [
    ...actions,
    ...pages,
    ...projectEntries(projects.data ?? [], (projectId, stage) =>
      then(() =>
        stage
          ? navigate({ to: "/projects/$projectId/stages/$stage", params: { projectId, stage } })
          : navigate({ to: "/projects/$projectId", params: { projectId } }),
      )(),
    ),
    ...itemEntries(status.personal_open ? (items.data ?? []) : [], (itemId) =>
      then(() => navigate({ to: "/items/$itemId", params: { itemId } }))(),
    ),
  ];
}
