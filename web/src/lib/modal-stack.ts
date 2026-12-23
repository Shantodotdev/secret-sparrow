import { createStore } from "./store";

/**
 * The open dialogs and drawers, oldest first. Only the last one is shown, so dialogs never
 * stack; the ones below keep their state and come back when it closes.
 */
export const modalStack = createStore<string[]>([]);
