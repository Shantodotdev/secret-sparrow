import { useEffect, useRef, useState } from "react";

/** How long the allow buttons stay off after a request appears or changes. */
export const GUARD_MS = 700;

/**
 * Remembers since when the current content has been on screen, so a click or key that was meant
 * for something else cannot allow it.
 */
export function createGuard() {
  let key: string | null = null;
  let since = 0;

  return {
    /** Notes what is on screen at `now`. Null means nothing is, so the next one starts over. */
    see(next: string | null, now: number) {
      if (next !== key) since = now;
      key = next;
    },
    /** Whether `wanted` has been on screen, unchanged, for long enough. */
    allows(wanted: string, now: number): boolean {
      return key === wanted && now - since >= GUARD_MS;
    },
  };
}

/**
 * The guard for a component. `armed` draws the buttons; `allows` is asked again at the moment of
 * a click. Both are false until `key` has been shown for {@link GUARD_MS}.
 */
export function useGuard(key: string | null) {
  const [guard] = useState(createGuard);
  const [armedKey, setArmedKey] = useState<string | null>(null);
  const latest = useRef(key);
  latest.current = key;

  // Content that changes is off again at once, also when it returns to an earlier form.
  if (armedKey !== null && armedKey !== key) setArmedKey(null);

  useEffect(() => {
    guard.see(key, performance.now());
    if (key === null) return;

    const timer = window.setTimeout(() => setArmedKey(key), GUARD_MS);
    return () => window.clearTimeout(timer);
  }, [guard, key]);

  return {
    armed: key !== null && armedKey === key,
    allows: () => latest.current !== null && guard.allows(latest.current, performance.now()),
  };
}
