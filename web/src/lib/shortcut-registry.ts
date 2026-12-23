import { useEffect, useLayoutEffect, useRef } from "react";
import { modalStack } from "./modal-stack";
import { createMatcher, parseShortcut, type Chord } from "./shortcuts";
import { createStore } from "./store";

/** A keyboard shortcut a screen offers while it is shown. */
export type Shortcut = {
  /** Such as "mod+k", "?" or "g h". */
  keys: string;
  /** Shown in the shortcut list. */
  label: string;
  group: "General" | "Go to" | "This screen";
  run: () => void;
  /** Also works while a dialog is open. */
  always?: boolean;
  /** Left out of the shortcut list. */
  hidden?: boolean;
};

type Registered = { chords: Chord[]; shortcut: () => Shortcut };

export const shortcutStore = createStore<Registered[]>([]);

/** Makes a shortcut work while the calling component is mounted. Pass null to leave it off. */
export function useShortcut(shortcut: Shortcut | null) {
  const latest = useRef(shortcut);
  useLayoutEffect(() => {
    latest.current = shortcut;
  });

  const keys = shortcut?.keys;
  useEffect(() => {
    if (!keys) return;
    const entry = { chords: parseShortcut(keys), shortcut: () => latest.current! };
    // The newest registration wins, so a screen can take over a key.
    shortcutStore.set((all) => [entry, ...all]);
    return () => shortcutStore.set((all) => all.filter((other) => other !== entry));
  }, [keys]);
}

function isTyping(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLElement &&
    (target.isContentEditable ||
      target.tagName === "TEXTAREA" ||
      (target instanceof HTMLInputElement && !["checkbox", "radio"].includes(target.type)))
  );
}

/** Listens for every registered shortcut. Call it once, at the root of the app. */
export function useShortcutListener() {
  useEffect(() => {
    const match = createMatcher();
    const listen = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.repeat) return;
      // Plain keys belong to the field being typed in. Ctrl shortcuts still work there.
      if (isTyping(event.target) && !event.ctrlKey && !event.metaKey) return;

      const open = modalStack.get().length > 0;
      const usable = shortcutStore.get().filter((entry) => !open || entry.shortcut().always);
      const found = match(usable, event, event.timeStamp);
      if (found === null) return;

      event.preventDefault();
      if (found !== "pending") found.shortcut().run();
    };

    window.addEventListener("keydown", listen);
    return () => window.removeEventListener("keydown", listen);
  }, []);
}
