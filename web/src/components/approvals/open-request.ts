import { createStore } from "../../lib/store";

/** The id of a request a screen asked to see. The approval dialog takes it and clears it. */
export const requestedApproval = createStore<string | null>(null);

export const openApproval = (id: string) => requestedApproval.set(() => id);
