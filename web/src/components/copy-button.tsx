import { useEffect, useRef, useState } from "react";
import type { Copied } from "../lib/api";
import { reportError } from "../lib/errors";
import { toast } from "../lib/toast";
import { Button } from "./button";

type CopyButtonProps = {
  /** What gets copied, such as "Copy password". */
  label: string;
  /** Asks the app to copy. The value never reaches the page. */
  copy: () => Promise<Copied>;
  size?: "sm" | "md";
};

/** Copies, shows a check for a moment and says when the clipboard is cleared. */
export function CopyButton({ label, copy, size = "sm" }: CopyButtonProps) {
  const [done, setDone] = useState(false);
  const [busy, setBusy] = useState(false);
  const timer = useRef(0);
  useEffect(() => () => window.clearTimeout(timer.current), []);

  const run = async () => {
    setBusy(true);
    try {
      const { clears_at } = await copy();
      toast.copied(clears_at);
      setDone(true);
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => setDone(false), 1500);
    } catch (error) {
      reportError(error);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Button
      variant="ghost"
      size={size}
      iconOnly
      icon={done ? "check" : "copy"}
      iconClassName={done ? "text-green" : ""}
      label={label}
      busy={busy}
      onClick={run}
    />
  );
}
