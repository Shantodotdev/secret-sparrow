import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { unsavedDraft } from "./ui-state";

/** Keeps something mounted for `exitMs` after `open` turns false, to play its exit. */
export function usePresence(open: boolean, exitMs: number) {
  const [present, setPresent] = useState(open);
  if (open && !present) setPresent(true);

  useEffect(() => {
    if (open || !present) return;
    const timer = window.setTimeout(() => setPresent(false), exitMs);
    return () => window.clearTimeout(timer);
  }, [open, present, exitMs]);

  return { present, closing: present && !open };
}

/** Whether a CSS media query matches. */
export function useMediaQuery(query: string): boolean {
  return useSyncExternalStore(
    (changed) => {
      const media = window.matchMedia(query);
      media.addEventListener("change", changed);
      return () => media.removeEventListener("change", changed);
    },
    () => window.matchMedia(query).matches,
  );
}

/**
 * Whether a split view has room for both sides. It holds still while a form has unsaved changes,
 * because switching between pane and drawer would build the form again and lose them.
 */
export function useSplitFits(): boolean {
  const fits = useMediaQuery("(min-width: 1100px)");
  const holding = unsavedDraft.use();
  const last = useRef(fits);
  if (!holding) last.current = fits;

  return last.current;
}

/** The time, updated every `ms` for as long as something asks. */
export function useNow(ms = 15_000): number {
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), ms);
    return () => window.clearInterval(timer);
  }, [ms]);

  return now;
}

/**
 * Whether content of a scroll box is out of view before or after what shows, kept current while
 * it scrolls and resizes. `onEnd` is called while the end is in view, only after a frame was
 * laid out, so content that is still growing does not count as seen.
 */
export function useOverflow(box: () => HTMLElement | null, axis: "x" | "y", onEnd?: () => void) {
  const [edges, setEdges] = useState({ before: false, after: false });

  // Without dependencies: the box and its children may be new after any render.
  useLayoutEffect(() => {
    const element = box();
    if (!element) return;

    const measure = () => {
      const before = axis === "x" ? element.scrollLeft : element.scrollTop;
      const hidden =
        axis === "x"
          ? element.scrollWidth - element.clientWidth
          : element.scrollHeight - element.clientHeight;
      // Scaled displays leave fractions of a pixel.
      const next = { before: before > 1.5, after: hidden - before > 1.5 };
      setEdges((now) => (now.before === next.before && now.after === next.after ? now : next));
      if (!next.after) onEnd?.();
    };
    const observer = new ResizeObserver(measure);
    for (const target of [element, ...element.children]) observer.observe(target);
    element.addEventListener("scroll", measure);
    return () => {
      observer.disconnect();
      element.removeEventListener("scroll", measure);
    };
  });

  return edges;
}

/**
 * Keeps focus off the page body when an entry leaves a list. Run the removal through the returned
 * function; `focus` then gets the place the entry had, or -1 when it was not listed.
 */
export function useFocusAfterRemoval(ids: string[], focus: (index: number) => void) {
  const pending = useRef<{ id: string; index: number } | null>(null);
  const focusLatest = useRef(focus);
  focusLatest.current = focus;
  const move = (index: number) => window.setTimeout(() => focusLatest.current(index));

  useEffect(() => {
    const gone = pending.current;
    if (!gone || ids.includes(gone.id)) return;
    pending.current = null;
    move(gone.index);
  });

  return async (id: string, remove: () => Promise<unknown>) => {
    const index = ids.indexOf(id);
    pending.current = index < 0 ? null : { id, index };
    try {
      await remove();
    } catch (error) {
      pending.current = null;
      throw error;
    }
    if (index < 0) move(index);
  };
}
