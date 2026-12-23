import { createStore } from "./store";

/** Set when a command needs the user to unlock again. The shell shows the unlock dialog. */
export const unlockRequest = createStore(false);

export const requestUnlock = () => unlockRequest.set(() => true);
export const closeUnlockRequest = () => unlockRequest.set(() => false);
