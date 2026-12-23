import { ApiError } from "./api";
import { toast } from "./toast";
import { requestUnlock } from "./unlock-request";

/** The sentence to show for a failure. Only the agent's own messages are passed on. */
export function errorMessage(error: unknown): string {
  return error instanceof ApiError ? error.message : "Something went wrong.";
}

/** Whether unlocking again is what fixes the failure. */
export function needsUnlock(error: unknown): boolean {
  return (
    error instanceof ApiError && ["locked", "needs_session", "personal_locked"].includes(error.code)
  );
}

/** Shows the unlock when that fixes the failure, and a toast otherwise. */
export function reportError(error: unknown) {
  if (needsUnlock(error)) requestUnlock();
  else toast.error(errorMessage(error));
}
