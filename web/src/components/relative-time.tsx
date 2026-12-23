import { dateTime, relativeTime } from "../lib/format";
import { useNow } from "../lib/hooks";
import { Tooltip } from "./tooltip";

/** "5 min ago", kept current, with the date and time in a tooltip. */
export function RelativeTime({ at }: { at: number }) {
  const now = useNow();

  return (
    <Tooltip text={dateTime(at)}>
      <time dateTime={new Date(at).toISOString()} className="whitespace-nowrap">
        {relativeTime(at, now)}
      </time>
    </Tooltip>
  );
}
