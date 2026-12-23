import { useState } from "react";
import type { ApiError } from "../../lib/api";
import { needsUnlock } from "../../lib/errors";

/**
 * Keeps a failed command's sentence for the form that sent it. Failures that an unlock fixes are
 * left to `useCommand`, which asks for the unlock.
 */
export function useFormError() {
  const [error, setError] = useState<string | null>(null);

  const onError = (failure: ApiError) => {
    if (needsUnlock(failure)) return false;
    setError(failure.message);
    return true;
  };

  return { error, onError, clear: () => setError(null) };
}
