import type { Approval } from "../../lib/api";

/** What the approval dialog shows, and what it has already seen. */
export type Queue = {
  open: boolean;
  /** The request on screen. */
  id: string | null;
  /** How that request looked last, kept to say what happened when it is gone. */
  shown: Approval | null;
  /** Ids that have been listed before, so only new ones open the dialog. */
  seen: ReadonlySet<string>;
  /** Ids answered here. The list may still hold them for a moment. */
  answered: ReadonlySet<string>;
  /** A new request waits for other dialogs to close. */
  wanted: boolean;
};

export const EMPTY_QUEUE: Queue = {
  open: false,
  id: null,
  shown: null,
  seen: new Set(),
  answered: new Set(),
  wanted: false,
};

/** The requests that still wait for an answer, oldest first. */
export function pendingApprovals(
  list: readonly Approval[],
  answered: ReadonlySet<string>,
  now: number,
): Approval[] {
  return list
    .filter((approval) => !answered.has(approval.id) && approval.expires_at > now)
    .sort((a, b) => a.asked_at - b.asked_at || a.id.localeCompare(b.id));
}

function show(queue: Queue, approval: Approval): Queue {
  return { ...queue, open: true, id: approval.id, shown: approval, wanted: false };
}

function close(queue: Queue): Queue {
  return { ...queue, open: false, id: null, wanted: false };
}

/**
 * Takes in the current list. A new request opens the dialog, but only while no other dialog is
 * open (`free`). The request on screen stays there, also when it has left the list.
 * Returns the same object when nothing changed.
 */
export function syncQueue(queue: Queue, pending: Approval[], free: boolean): Queue {
  let next = queue;
  if (pending.some((approval) => !queue.seen.has(approval.id))) {
    const seen = new Set([...queue.seen, ...pending.map((approval) => approval.id)]);
    next = { ...next, seen, wanted: true };
  }

  if (next.open) {
    const current = pending.find((approval) => approval.id === next.id);
    if (current && current !== next.shown) next = { ...next, shown: current };
    // Everything new is counted in the open dialog already.
    if (next.wanted) next = { ...next, wanted: false };
    return next;
  }

  if (!next.wanted) return next;
  if (pending.length === 0) return { ...next, wanted: false };

  return free ? show(next, pending[0]!) : next;
}

/** The user picked a request from a list. */
export function openQueue(queue: Queue, approval: Approval): Queue {
  return show(queue, approval);
}

/** Closes without deciding. Only a new request opens the dialog again. */
export function dismissQueue(queue: Queue): Queue {
  return close(queue);
}

/** Moves to the oldest other request, or closes. */
export function nextInQueue(queue: Queue, pending: Approval[]): Queue {
  const next = pending.find((approval) => approval.id !== queue.id);

  return next ? show(queue, next) : close(queue);
}

/** Records an answer given here and moves on. */
export function answerQueue(queue: Queue, id: string, pending: Approval[]): Queue {
  const answered = new Set([...queue.answered, id]);
  const marked = { ...queue, answered };
  // The answer may arrive after the dialog was closed or moved elsewhere.
  if (queue.id !== id) return marked;

  return nextInQueue(
    marked,
    pending.filter((approval) => approval.id !== id),
  );
}
