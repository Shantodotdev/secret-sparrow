import { expect, test } from "bun:test";
import type { Approval } from "../../lib/api";
import { answerQueue, dismissQueue, EMPTY_QUEUE, pendingApprovals, syncQueue } from "./queue";

function request(id: string, asked_at: number): Approval {
  return {
    id,
    asked_at,
    expires_at: asked_at + 1_000,
    kind: {
      import: {
        added: [],
        changed: [],
        unchanged: 0,
        new_project: false,
        origin: null,
        program: null,
      },
    },
    project: "demo",
    project_name: "Demo",
    stage: "dev",
    protected: false,
    caller: { pid: 1, program: null, command: [] },
    folder: "/tmp/demo",
  };
}

const older = request("a", 10);
const newer = request("b", 20);

test("the oldest request opens first and expired or answered ones do not count", () => {
  expect(pendingApprovals([newer, older], new Set(), 0).map((entry) => entry.id)).toEqual([
    "a",
    "b",
  ]);
  expect(pendingApprovals([newer, older], new Set(["b"]), 1_010)).toEqual([]);
});

test("a new request waits for another dialog to close", () => {
  const waiting = syncQueue(EMPTY_QUEUE, [older], false);
  expect(waiting.open).toBe(false);
  expect(syncQueue(waiting, [older], true).id).toBe("a");
});

test("a dismissed request stays away until another one arrives", () => {
  const closed = dismissQueue(syncQueue(EMPTY_QUEUE, [older], true));
  expect(syncQueue(closed, [older], true).open).toBe(false);
  expect(syncQueue(closed, [older, newer], true).id).toBe("a");
});

test("a request that left the list stays on screen and is not replaced", () => {
  const open = syncQueue(EMPTY_QUEUE, [older, newer], true);
  const after = syncQueue(open, [newer], true);

  expect(after.id).toBe("a");
  expect(after.shown).toBe(older);
});

test("an answer moves to the next request, and the last one closes the dialog", () => {
  const open = syncQueue(EMPTY_QUEUE, [older, newer], true);
  const second = answerQueue(open, "a", [older, newer]);
  expect(second.id).toBe("b");
  expect(answerQueue(second, "b", [newer]).open).toBe(false);
});

test("a late answer does not move a dialog that shows another request", () => {
  const open = syncQueue(EMPTY_QUEUE, [older, newer], true);
  const moved = answerQueue(open, "a", [older, newer]);
  expect(answerQueue(moved, "a", [newer]).id).toBe("b");
});
