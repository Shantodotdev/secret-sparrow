import { createStore } from "./store";

export type Toast =
  | { id: number; kind: "error"; message: string }
  | { id: number; kind: "copied"; from: number; clearsAt: number };

export const toastStore = createStore<Toast[]>([]);

let lastId = 0;

export const toast = {
  /** Says in plain words what failed. The same message is not stacked twice. */
  error(message: string) {
    lastId += 1;
    const next: Toast = { id: lastId, kind: "error", message };
    toastStore.set((all) =>
      [...all.filter((other) => !("message" in other && other.message === message)), next].slice(
        -4,
      ),
    );
  },

  /** Says that something was copied and when the clipboard is cleared. Replaces the last one. */
  copied(clearsAt: number) {
    lastId += 1;
    const next: Toast = { id: lastId, kind: "copied", from: Date.now(), clearsAt };
    toastStore.set((all) => [...all.filter((other) => other.kind !== "copied"), next]);
  },

  dismiss(id: number) {
    toastStore.set((all) => all.filter((other) => other.id !== id));
  },

  clear() {
    toastStore.set(() => []);
  },
};
