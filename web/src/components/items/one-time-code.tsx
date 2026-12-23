import { useQuery } from "@tanstack/react-query";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type OneTimeCode } from "../../lib/api";
import { reportError } from "../../lib/errors";
import { useNow } from "../../lib/hooks";
import { settingsQuery } from "../../lib/queries";
import { Button } from "../button";

const RADIUS = 7;
const AROUND = 2 * Math.PI * RADIUS;

/** Splits a code into two halves, which are easier to read and type. */
const grouped = (code: string) => {
  const half = Math.ceil(code.length / 2);
  return `${code.slice(0, half)} ${code.slice(half)}`;
};

/** How much of the current code's time is left. */
function Countdown({ code }: { code: OneTimeCode }) {
  const now = useNow(250);
  const left = Math.max(0, Math.ceil((code.valid_until - now) / 1000));
  const share = Math.min(1, left / Math.max(1, code.period));

  return (
    <span className="flex items-center gap-1.5 text-xs text-muted tabular-nums">
      <svg aria-hidden viewBox="0 0 18 18" className="size-4.5 -rotate-90">
        <circle
          cx="9"
          cy="9"
          r={RADIUS}
          fill="none"
          strokeWidth="2.5"
          className="stroke-selected"
        />
        <circle
          cx="9"
          cy="9"
          r={RADIUS}
          fill="none"
          strokeWidth="2.5"
          strokeDasharray={AROUND}
          strokeDashoffset={AROUND * (1 - share)}
          className={left <= 5 ? "stroke-yellow" : "stroke-focus"}
        />
      </svg>
      <span className="w-7">{left}s</span>
    </span>
  );
}

/**
 * A one-time code, masked until asked for. While shown it is read again when it runs out. It
 * hides after the reveal time, when the window loses focus and when it is removed.
 */
export function OneTimeCodeValue({ item, field }: { item: string; field: string }) {
  const [code, setCode] = useState<OneTimeCode | null>(null);
  const [shown, setShown] = useState(false);
  // Counts hides, so a slow answer that arrives after one is thrown away.
  const generation = useRef(0);
  const seconds = useQuery(settingsQuery).data?.reveal_seconds ?? 30;

  const hide = useCallback(() => {
    generation.current += 1;
    setShown(false);
    setCode(null);
  }, []);

  const read = useCallback(async () => {
    const started = generation.current;
    try {
      const next = await api.call("one_time_code", { id: item, field });
      if (generation.current === started) setCode(next);
    } catch (error) {
      if (generation.current !== started) return;
      hide();
      reportError(error);
    }
  }, [item, field, hide]);

  useEffect(() => {
    window.addEventListener("blur", hide);
    return () => {
      window.removeEventListener("blur", hide);
      generation.current += 1;
    };
  }, [hide]);

  useEffect(() => {
    if (!shown) return;
    const timer = window.setTimeout(hide, seconds * 1000);
    return () => window.clearTimeout(timer);
  }, [shown, seconds, hide]);

  useEffect(() => {
    if (!code) return;
    // At least a second apart, in case the clocks disagree.
    const wait = Math.max(1000, code.valid_until - Date.now());
    const timer = window.setTimeout(read, wait);
    return () => window.clearTimeout(timer);
  }, [code, read]);

  return (
    <span className="flex min-w-0 items-center gap-2">
      <span className="flex min-w-0 flex-1 items-center gap-3">
        {code ? (
          <>
            <span className="font-mono text-lg whitespace-nowrap select-text">
              {grouped(code.code)}
            </span>
            <Countdown code={code} />
          </>
        ) : (
          <span role="img" aria-label="Hidden code" className="font-mono tracking-widest text-soft">
            ••• •••
          </span>
        )}
      </span>
      <Button
        variant="ghost"
        size="sm"
        iconOnly
        icon={shown ? "eye-off" : "eye"}
        label={`${shown ? "Hide" : "Reveal"} one-time code`}
        onClick={() => {
          if (shown) return hide();
          setShown(true);
          void read();
        }}
      />
    </span>
  );
}
