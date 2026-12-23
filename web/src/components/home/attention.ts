import type { Overview } from "../../lib/api";
import { count } from "../../lib/format";

export const BACKUP_MAX_AGE_DAYS = 14;
const DAY = 24 * 3_600_000;

export type Concern = {
  id: "weak" | "reused" | "pin" | "backup" | "drill" | "key-file" | "locked";
  text: string;
  to: "/report" | "/settings/security" | "/settings/backup";
  tone: "yellow" | "red" | "blue";
};

/** Whether there is no backup, or the last one is too old to rely on. */
export function backupOverdue(lastBackupAt: number | null, now: number): boolean {
  return lastBackupAt === null || now - lastBackupAt > BACKUP_MAX_AGE_DAYS * DAY;
}

/** What the user should look after, most pressing first. */
export function concerns(overview: Overview, now: number): Concern[] {
  const list: Concern[] = [];
  const add = (id: Concern["id"], tone: Concern["tone"], text: string, to: Concern["to"]) =>
    list.push({ id, tone, text, to });
  const { weak_passwords: weak, reused_passwords: reused, last_backup_at: backup } = overview;

  if (backupOverdue(backup, now)) {
    const text =
      backup === null
        ? "Never backed up"
        : `Last backup was ${count(Math.floor((now - backup) / DAY), "day")} ago`;
    add("backup", "red", text, "/settings/backup");
  }
  if (weak) add("weak", "red", count(weak, "weak password"), "/report");
  if (reused) add("reused", "yellow", count(reused, "reused password"), "/report");
  if (overview.items > 0 && weak === null) {
    add("locked", "blue", "Unlock personal items to check passwords", "/report");
  }
  if (!overview.has_pin) add("pin", "yellow", "No PIN set", "/settings/security");
  if (overview.drill_due) add("drill", "yellow", "Restore drill is due", "/settings/backup");
  if (overview.secret_key_place === "file") {
    add("key-file", "yellow", "The device key is kept in a file", "/settings/security");
  }

  return list;
}
