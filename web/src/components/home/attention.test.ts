import { expect, test } from "bun:test";
import type { Overview } from "../../lib/api";
import { concerns } from "./attention";

const DAY = 24 * 3_600_000;
const calm: Overview = {
  projects: 1,
  env_keys: 3,
  items: 4,
  weak_passwords: 0,
  reused_passwords: 0,
  last_backup_at: 100 * DAY,
  drill_due: false,
  has_pin: true,
  has_security_key: false,
  secret_key_place: "keyring",
};
const ids = (change: Partial<Overview>, now = 101 * DAY) =>
  concerns({ ...calm, ...change }, now).map((concern) => concern.id);

test("a backup counts as overdue only after two weeks, or when there is none", () => {
  expect(ids({}, 114 * DAY)).toEqual([]);
  expect(ids({}, 115 * DAY)).toEqual(["backup"]);
  expect(ids({ last_backup_at: null })).toEqual(["backup"]);
});

test("locked personal items are not reported as free of weak passwords", () => {
  expect(ids({ weak_passwords: null, reused_passwords: null })).toEqual(["locked"]);
  expect(ids({ items: 0, weak_passwords: null, reused_passwords: null })).toEqual([]);
});
