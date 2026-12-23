import type { ActivityEntry } from "../../lib/api";
import { dateTime } from "../../lib/format";
import { visibleCommand, visibleText } from "../../lib/untrusted";
import { ScrollBox } from "../approvals/command-box";
import { KeyChips } from "../approvals/key-chips";
import { TONES } from "../badge";
import { Icon } from "../icon";
import { clockTime, hasDetails, lookOf, sentence } from "./sentence";

/** The round, colored icon of a kind of event. */
export function EventIcon({ event }: { event: ActivityEntry["event"] }) {
  const { icon, tone } = lookOf(event);

  return (
    <span className={`grid size-7 shrink-0 place-items-center rounded-full ${TONES[tone]}`}>
      <Icon name={icon} size={14} />
    </span>
  );
}

function Details({ entry }: { entry: ActivityEntry }) {
  const label = "text-xs text-muted";

  return (
    <dl className="grid grid-cols-1 gap-x-4 gap-y-1.5 pr-3 pb-3 pl-13 split:grid-cols-[6rem_minmax(0,1fr)]">
      {entry.command.length > 0 && (
        <>
          <dt className={label}>Command</dt>
          <dd className="max-w-200 min-w-0">
            <ScrollBox label="Command" text={visibleCommand(entry.command)} />
          </dd>
        </>
      )}
      {entry.folder !== null && (
        <>
          <dt className={label}>Folder</dt>
          <dd className="min-w-0 font-mono text-sm wrap-anywhere">{visibleText(entry.folder)}</dd>
        </>
      )}
      {entry.keys.length > 0 && (
        <>
          <dt className={label}>Keys</dt>
          <dd className="min-w-0">
            <KeyChips names={entry.keys} />
          </dd>
        </>
      )}
      {entry.program !== null && (
        <>
          <dt className={label}>Program</dt>
          <dd className="min-w-0 font-mono text-sm wrap-anywhere">{visibleText(entry.program)}</dd>
        </>
      )}
    </dl>
  );
}

type EntryRowProps = {
  entry: ActivityEntry;
  projectName: string | null;
  expanded: boolean;
  onToggle: () => void;
};

/** One event. Those with more to tell open to show it. */
export function EntryRow({ entry, projectName, expanded, onToggle }: EntryRowProps) {
  const expandable = hasDetails(entry);
  const text = sentence(entry, projectName);

  return (
    <div className={`rounded-md ${expanded ? "bg-raised" : ""}`}>
      <button
        type="button"
        data-row
        aria-expanded={expandable ? expanded : undefined}
        aria-disabled={!expandable || undefined}
        onClick={expandable ? onToggle : undefined}
        className="flex h-row w-full min-w-0 items-center gap-3 rounded-md px-3 text-left -outline-offset-2! hover:bg-hover"
      >
        <EventIcon event={entry.event} />
        <span className="min-w-0 flex-1 truncate" title={text}>
          {text}
        </span>
        <time
          dateTime={new Date(entry.at).toISOString()}
          title={dateTime(entry.at)}
          className="shrink-0 text-sm text-muted tabular-nums"
        >
          {clockTime(entry.at)}
        </time>
        <Icon
          name={expanded ? "chevron-down" : "chevron-right"}
          className={`text-muted ${expandable ? "" : "invisible"}`}
        />
      </button>
      {expanded && <Details entry={entry} />}
    </div>
  );
}
