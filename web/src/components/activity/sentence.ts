import type { ActivityEntry, ActivityEvent } from "../../lib/api";
import { count, dateOnly } from "../../lib/format";
import { visibleText } from "../../lib/untrusted";
import type { Tone } from "../badge";
import type { IconName } from "../icon";
import { shortCommand } from "../approvals/wording";

const LOOKS: Record<ActivityEvent, [IconName, Tone]> = {
  unlocked: ["unlock", "blue"],
  unlock_failed: ["alert-circle", "red"],
  locked: ["lock", "neutral"],
  run_allowed: ["play", "green"],
  run_denied: ["close", "red"],
  rule_added: ["shield-check", "purple"],
  rule_revoked: ["shield-alert", "yellow"],
  project_changed: ["folder", "cyan"],
  key_added: ["plus", "green"],
  key_rotated: ["refresh", "cyan"],
  key_deleted: ["trash", "red"],
  revealed: ["eye", "yellow"],
  imported: ["download", "cyan"],
  exported: ["upload", "yellow"],
  backed_up: ["archive", "green"],
  restored: ["archive", "yellow"],
  settings_changed: ["settings", "neutral"],
};

export const lookOf = (event: ActivityEvent) => ({ icon: LOOKS[event][0], tone: LOOKS[event][1] });

/** The kinds offered by the filter, each with the events it stands for. */
export const EVENT_GROUPS = [
  { value: "runs", label: "Runs", events: ["run_allowed", "run_denied"] },
  { value: "rules", label: "Rules", events: ["rule_added", "rule_revoked"] },
  {
    value: "keys",
    label: "Keys and projects",
    events: ["key_added", "key_rotated", "key_deleted", "imported", "project_changed"],
  },
  { value: "access", label: "Lock and unlock", events: ["unlocked", "unlock_failed", "locked"] },
  { value: "values", label: "Reveals and exports", events: ["revealed", "exported"] },
  {
    value: "safety",
    label: "Backups and settings",
    events: ["backed_up", "restored", "settings_changed"],
  },
] as const satisfies { value: string; label: string; events: ActivityEvent[] }[];

/** Entries of one group and project. "all" leaves that choice open. */
export function filterEntries(
  entries: ActivityEntry[],
  group: string,
  project: string,
): ActivityEntry[] {
  const events: readonly ActivityEvent[] | undefined = EVENT_GROUPS.find(
    (entry) => entry.value === group,
  )?.events;

  return entries.filter(
    (entry) =>
      (!events || events.includes(entry.event)) && (project === "all" || entry.project === project),
  );
}

/** One plain sentence about an entry. `projectName` is the name of its project, if it has one. */
export function sentence(entry: ActivityEntry, projectName: string | null): string {
  const place = [projectName ?? entry.project, entry.stage]
    .filter((part) => part !== null)
    .map(visibleText)
    .join(", ");
  const at = (word: string) => (place ? ` ${word} ${place}` : "");
  const command = entry.command.length > 0 ? shortCommand(entry.command) : null;
  const detail = entry.detail ? visibleText(entry.detail) : null;
  const withDetail = (text: string) => (detail ? `${text}: ${detail}` : text);
  const [first] = entry.keys;
  const keys =
    entry.keys.length === 1 && first !== undefined
      ? visibleText(first)
      : count(entry.keys.length, "key");

  switch (entry.event) {
    case "run_allowed": {
      const got = entry.keys.length > 0 ? `got ${count(entry.keys.length, "key")}` : "was allowed";
      return `${command ?? "A command"} ${got}${at(entry.keys.length > 0 ? "of" : "for")}`;
    }
    case "run_denied":
      return `${command ?? "A command"} was denied${at("for")}`;
    case "rule_added":
      return `Rule saved for ${command ?? "a command"}${at("in")}`;
    case "rule_revoked":
      return `Rule revoked for ${command ?? "a command"}${at("in")}`;
    case "project_changed":
      return `${withDetail("Project changed")}${detail ? "" : at("in")}`;
    case "key_added":
      return `${entry.keys.length > 0 ? keys : "A key"} added${at("to")}`;
    case "key_rotated":
      return `${entry.keys.length > 0 ? keys : "A key"} rotated${at("in")}`;
    case "key_deleted":
      return `${entry.keys.length > 0 ? keys : "A key"} deleted${at("from")}`;
    case "imported":
      return entry.keys.length > 0 ? `${keys} imported${at("into")}` : withDetail("Imported");
    case "revealed":
      if (entry.keys.length > 0) return `${keys} revealed${at("in")}`;
      return withDetail("Revealed");
    case "exported":
      return withDetail("Exported");
    case "unlocked":
      return detail ? `Unlocked with ${detail}` : "Unlocked";
    case "unlock_failed":
      return withDetail("Unlock failed");
    case "locked":
      return withDetail("Locked");
    case "backed_up":
      return detail ? `Backed up to ${detail}` : "Backed up";
    case "restored":
      return withDetail("Restored a backup or earlier version");
    case "settings_changed":
      return withDetail("Settings changed");
  }
}

/** Whether there is more to show than the sentence. */
export const hasDetails = (entry: ActivityEntry) =>
  entry.command.length > 0 ||
  entry.keys.length > 1 ||
  entry.folder !== null ||
  entry.program !== null;

export type DayRow =
  | { kind: "day"; key: string; label: string }
  | { kind: "entry"; key: string; entry: ActivityEntry };

const dayKey = (at: number) => new Date(at).toDateString();

/** The entries, newest first, with a heading before each day. */
export function dayRows(entries: ActivityEntry[], now: number): DayRow[] {
  const yesterday = new Date(now);
  yesterday.setDate(yesterday.getDate() - 1);
  const names = new Map([
    [dayKey(now), "Today"],
    [yesterday.toDateString(), "Yesterday"],
  ]);
  const rows: DayRow[] = [];
  let day: string | null = null;

  for (const entry of entries) {
    const key = dayKey(entry.at);
    if (key !== day) {
      day = key;
      rows.push({ kind: "day", key, label: names.get(key) ?? dateOnly(entry.at) });
    }
    rows.push({ kind: "entry", key: entry.id, entry });
  }

  return rows;
}

/** "14:05" */
export function clockTime(at: number): string {
  return new Intl.DateTimeFormat("en-GB", { timeStyle: "short" }).format(at);
}
