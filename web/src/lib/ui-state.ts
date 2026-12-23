import { createStore } from "./store";

/** The dialogs the shell owns, so any screen can open them. */
export const shellDialog = createStore<"palette" | "shortcuts" | "new-project" | null>(null);

export const openDialog = (name: "palette" | "shortcuts" | "new-project") =>
  shellDialog.set(() => name);
export const closeDialog = () => shellDialog.set(() => null);

/** Whether a form on the screen has changes that were not saved. */
export const unsavedDraft = createStore(false);
