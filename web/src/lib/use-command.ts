import { useCallback, useRef, useState } from "react";
import { api, ApiError, type Commands } from "./api";
import { reportError } from "./errors";

type Options<Reply> = {
  onDone?: (reply: Reply) => void;
  /** Return true when the screen showed the failure itself, to skip the toast and unlock. */
  onError?: (error: ApiError) => boolean;
};

/**
 * Runs a command that changes something or returns a secret. `run` resolves to the answer, or to
 * undefined after a failure, which it has already reported. A second `run` while one is busy does
 * nothing.
 *
 * Arguments and answers are not kept anywhere, so secrets can go through it.
 */
export function useCommand<Name extends keyof Commands>(
  name: Name,
  options: Options<Commands[Name]["reply"]> = {},
) {
  const [busy, setBusy] = useState(false);
  const running = useRef(false);
  const latest = useRef(options);
  latest.current = options;

  const run = useCallback(
    async (args: Commands[Name]["args"]): Promise<Commands[Name]["reply"] | undefined> => {
      if (running.current) return undefined;
      running.current = true;
      setBusy(true);

      try {
        const reply = await api.call(name, args);
        latest.current.onDone?.(reply);
        return reply;
      } catch (error) {
        const handled = error instanceof ApiError && latest.current.onError?.(error);
        if (!handled) reportError(error);
        return undefined;
      } finally {
        running.current = false;
        setBusy(false);
      }
    },
    [name],
  );

  return { run, busy };
}
