import { shortcutStore } from "../../lib/shortcut-registry";
import { shortcutKeys } from "../../lib/shortcuts";
import { Kbd } from "../kbd";
import { Modal } from "../modal";

const GROUPS = ["General", "Go to", "This screen"] as const;

/** Every shortcut that works on the current screen. */
export function ShortcutList({ open, onClose }: { open: boolean; onClose: () => void }) {
  const shortcuts = shortcutStore
    .use()
    .map((entry) => entry.shortcut())
    .filter((shortcut) => !shortcut.hidden)
    .filter(
      (shortcut, index, all) => all.findIndex((other) => other.keys === shortcut.keys) === index,
    )
    .reverse();

  return (
    <Modal open={open} onClose={onClose} title="Keyboard shortcuts" size="lg">
      <div className="columns-2 gap-8 max-sm:columns-1">
        {GROUPS.map((group) => {
          const members = shortcuts.filter((shortcut) => shortcut.group === group);
          if (members.length === 0) return null;

          return (
            <section key={group} aria-label={group} className="mb-4 break-inside-avoid">
              <p className="mb-1.5 section-label">{group}</p>
              {members.map((shortcut) => (
                <div key={shortcut.keys} className="flex h-8 items-center justify-between gap-4">
                  <span className="min-w-0 truncate text-soft">{shortcut.label}</span>
                  <span className="flex gap-1">
                    {shortcutKeys(shortcut.keys).map((key) => (
                      <Kbd key={key}>{key}</Kbd>
                    ))}
                  </span>
                </div>
              ))}
            </section>
          );
        })}
      </div>
    </Modal>
  );
}
