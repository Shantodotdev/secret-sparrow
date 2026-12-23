import { useEffect } from "react";
import { api } from "./api";

/** At most one signal in this time. The shortest idle time in the settings is a minute. */
const EVERY_MS = 20_000;
const INPUT = ["pointerdown", "keydown", "wheel"] as const;

/**
 * Tells the agent that someone is using the app, so it does not lock while they read or search.
 * Reading a list does not tell it, because the app also does that on its own.
 */
export function usePresenceSignal(personal: boolean) {
  useEffect(() => {
    let last = 0;
    const signal = () => {
      if (Date.now() - last < EVERY_MS) return;
      last = Date.now();
      // A failure means that the vault is locked, which the agent's state already shows.
      api.call("touch", { personal }).catch(() => {});
    };

    for (const name of INPUT) window.addEventListener(name, signal, { passive: true });
    return () => {
      for (const name of INPUT) window.removeEventListener(name, signal);
    };
  }, [personal]);
}
