import { useQuery } from "@tanstack/react-query";
import { useCallback, useEffect, useRef, useState } from "react";
import { reportError } from "../lib/errors";
import { settingsQuery } from "../lib/queries";
import { Button } from "./button";
import { Masked } from "./masked";

type RevealValueProps = {
  /** What is revealed, such as "password". */
  label: string;
  /** Reads the plain value. Call the reveal command directly, never through a query. */
  reveal: () => Promise<string>;
  /** Keeps line breaks, for notes. */
  multiline?: boolean;
};

/**
 * A secret, masked until clicked. It hides again after the time in the settings, when the window
 * loses focus and when it is removed. The value is held only in this component's state.
 */
export function RevealValue({ label, reveal, multiline }: RevealValueProps) {
  const [value, setValue] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // Counts hides, so a slow answer that arrives after one is thrown away.
  const generation = useRef(0);
  const seconds = useQuery(settingsQuery).data?.reveal_seconds ?? 30;

  const hide = useCallback(() => {
    generation.current += 1;
    setValue(null);
    setBusy(false);
  }, []);

  useEffect(() => {
    window.addEventListener("blur", hide);
    return () => {
      window.removeEventListener("blur", hide);
      generation.current += 1;
    };
  }, [hide]);

  useEffect(() => {
    if (value === null) return;
    const timer = window.setTimeout(hide, seconds * 1000);
    return () => window.clearTimeout(timer);
  }, [value, seconds, hide]);

  const show = async () => {
    const started = generation.current;
    setBusy(true);
    try {
      const plain = await reveal();
      if (generation.current === started) setValue(plain);
    } catch (error) {
      if (generation.current === started) reportError(error);
    } finally {
      if (generation.current === started) setBusy(false);
    }
  };

  return (
    <span className="flex min-w-0 items-center gap-2">
      <span className="min-w-0 flex-1">
        {value === null ? (
          <Masked />
        ) : (
          <span
            className={`block font-mono text-sm select-text ${multiline ? "max-h-60 overflow-y-auto break-words whitespace-pre-wrap" : "overflow-x-auto whitespace-pre"}`}
          >
            {value}
          </span>
        )}
      </span>
      <Button
        variant="ghost"
        size="sm"
        iconOnly
        icon={value === null ? "eye" : "eye-off"}
        label={`${value === null ? "Reveal" : "Hide"} ${label}`}
        busy={busy}
        onClick={value === null ? show : hide}
      />
    </span>
  );
}
