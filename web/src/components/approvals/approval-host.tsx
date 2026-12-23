import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { useStatus } from "../../lib/agent-state";
import type { Approval, ApiError, Decision, Proof } from "../../lib/api";
import { useMediaQuery, useNow } from "../../lib/hooks";
import { modalStack } from "../../lib/modal-stack";
import { approvalsQuery } from "../../lib/queries";
import { useCommand } from "../../lib/use-command";
import { Button } from "../button";
import { Icon } from "../icon";
import { Modal } from "../modal";
import { useGuard } from "./guard";
import { requestedApproval } from "./open-request";
import { firstWay, ProofField, toProof, type Way } from "./proof-field";
import {
  answerQueue,
  dismissQueue,
  EMPTY_QUEUE,
  nextInQueue,
  openQueue,
  pendingApprovals,
  syncQueue,
} from "./queue";
import { RequestDetails } from "./request-details";
import { approvalTitle, coverText, timeLeft } from "./wording";

/** Failures that belong under the proof field instead of in a toast. */
const PROOF_ERRORS = ["wrong_credentials", "needs_proof", "too_many_attempts", "needs_password"];

/** What is typed for one request. It is dropped when another one is shown. */
type Typed = { id: string | null; way: Way; secret: string; problem: string | null };

/**
 * The gate between agents and secrets. Opens by itself for a new request, one at a time and
 * oldest first, and never decides anything without a click on a button.
 */
export function ApprovalHost() {
  const status = useStatus();
  const queries = useQueryClient();
  const { data } = useQuery(approvalsQuery);
  const now = useNow(1000);
  const stack = modalStack.use();
  const requested = requestedApproval.use();
  const [queue, setQueue] = useState(EMPTY_QUEUE);
  const [typed, setTyped] = useState<Typed>({ id: null, way: "pin", secret: "", problem: null });
  // The content whose end has been in view.
  const [seen, setSeen] = useState<string | null>(null);
  const short = useMediaQuery("(max-height: 560px)");
  const hint = useId();
  const denyButton = useRef<HTMLButtonElement>(null);
  const closeButton = useRef<HTMLButtonElement>(null);

  // The clock of useNow lags a little; a request that just arrived is never expired.
  const pending = pendingApprovals(data ?? [], queue.answered, now);
  const synced = syncQueue(queue, pending, stack.length === 0);
  if (synced !== queue) setQueue(synced);

  useEffect(() => {
    if (!requested || !data) return;
    const wanted = data.find((approval) => approval.id === requested);
    if (wanted) setQueue((current) => openQueue(current, wanted));
    requestedApproval.set(() => null);
  }, [requested, data]);

  if (typed.id !== queue.id) {
    setTyped({ id: queue.id, way: firstWay(status.pin_ready), secret: "", problem: null });
  }

  const decide = useCommand("decide", {
    onError: (error: ApiError) => {
      if (error.code === "not_found") {
        void queries.invalidateQueries({ queryKey: approvalsQuery.queryKey });
        return true;
      }
      if (!PROOF_ERRORS.includes(error.code)) return false;

      const way = error.code === "needs_password" ? "password" : typed.way;
      setTyped((current) => ({ ...current, way, problem: error.message }));
      return true;
    },
  });

  const approval = queue.shown;
  const live = pending.find((entry) => entry.id === queue.id);
  const gone = queue.open && !live && !decide.busy;
  // Another dialog on top hides this one; when it closes, the buttons wait again.
  const visible = queue.open && stack.length <= 1;
  const contentKey = visible && live ? JSON.stringify(live) : null;
  const guard = useGuard(contentKey);
  const reviewed = contentKey !== null && seen === contentKey;
  if (seen !== null && seen !== contentKey) setSeen(null);

  // Every new or changed request starts on Deny, whatever was focused before.
  useEffect(() => {
    if (contentKey) denyButton.current?.focus();
  }, [contentKey]);
  useEffect(() => {
    if (gone && visible) closeButton.current?.focus();
  }, [gone, visible]);

  if (!approval) return null;

  const run = "run" in approval.kind ? approval.kind.run : null;
  const lasting = run !== null && !approval.protected;
  const position = live ? pending.indexOf(live) + 1 : 0;
  const close = () => setQueue(dismissQueue);

  const send = async (target: Approval, decision: Decision, proof: Proof | null) => {
    const reply = await decide.run({ id: target.id, decision, proof });
    if (reply) setQueue((current) => answerQueue(current, target.id, pending));
  };

  const allow = (decision: Exclude<Decision, "deny">) => {
    if (!live || decide.busy || !reviewed || !guard.allows()) return;
    if (!live.protected) return void send(live, decision, null);

    const proof = toProof(typed.way, typed.secret);
    if (!proof) {
      const what = typed.way === "pin" ? "your PIN" : "the master password";
      return setTyped({ ...typed, problem: `Enter ${what} first.` });
    }
    setTyped({ ...typed, secret: "", problem: null });
    void send(live, decision, proof);
  };
  const deny = () => {
    if (live && !decide.busy && guard.allows()) void send(live, "deny", null);
  };

  // A held key must not answer one request after another.
  const ignoreRepeat = (event: KeyboardEvent) => {
    if (event.repeat && (event.key === "Enter" || event.key === " ")) event.preventDefault();
  };

  const allowButton = (decision: Exclude<Decision, "deny">, label: string) => (
    <Button
      variant={decision === "once" ? "primary" : "secondary"}
      // Not `disabled`: focus stays where it is while the buttons wait.
      aria-disabled={!guard.armed || !reviewed || undefined}
      aria-describedby={reviewed ? undefined : hint}
      className="aria-disabled:opacity-50"
      busy={decide.busy}
      onClick={() => allow(decision)}
    >
      {label}
    </Button>
  );

  const explanation = (
    <>
      {lasting && <p className="mb-1 text-sm wrap-anywhere">{coverText(run.scope, run.root)}</p>}
      {run && (
        <p className="text-xs text-muted">An approved command can change what it does later.</p>
      )}
    </>
  );

  const footer = gone ? (
    <>
      {pending.length > 0 && (
        <Button onClick={() => setQueue((current) => nextInQueue(current, pending))}>
          Show next request
        </Button>
      )}
      <Button ref={closeButton} variant="primary" onClick={close}>
        Close
      </Button>
    </>
  ) : (
    <div className="w-full" onKeyDown={ignoreRepeat}>
      {approval.protected && (
        <ProofField
          way={typed.way}
          onWay={(way) => setTyped({ ...typed, way, secret: "", problem: null })}
          secret={typed.secret}
          onSecret={(secret) => setTyped({ ...typed, secret, problem: null })}
          error={typed.problem}
        />
      )}
      {run?.unmasked && (
        <p className="mb-2 flex items-center gap-2 rounded-md bg-red-tint px-3 py-2 font-medium text-red">
          <Icon name="warning" />
          The output will show real values
        </p>
      )}
      {run && !short && <div className="mb-3">{explanation}</div>}
      <div className="flex flex-wrap items-center justify-end gap-2">
        <Button
          ref={denyButton}
          data-autofocus
          aria-disabled={!guard.armed || undefined}
          className="aria-disabled:opacity-50"
          onClick={deny}
        >
          Deny
        </Button>
        <p id={hint} className="mr-auto min-w-0 flex-1 text-xs text-yellow">
          {!reviewed && "Scroll to see everything"}
        </p>
        {allowButton("once", "Allow once")}
        {lasting && allowButton("eight_hours", "Allow for 8 hours")}
        {lasting && allowButton("always", "Always allow")}
      </div>
    </div>
  );

  return (
    <Modal
      open={queue.open}
      onClose={close}
      title={approvalTitle(approval)}
      size="lg"
      hideHeader
      contentKey={contentKey}
      onEndSeen={() => setSeen(contentKey)}
      footer={footer}
    >
      <div className="sticky top-0 z-10 flex items-start gap-3 rounded-t-xl border-b border-line bg-panel px-5 py-3 [@media(max-height:560px)]:py-1.5">
        <div className="min-w-0 flex-1">
          <p aria-hidden className="text-lg font-semibold">
            {approvalTitle(approval)}
          </p>
          <p className="flex gap-3 text-xs text-muted tabular-nums">
            {position > 0 && pending.length > 1 && (
              <span aria-live="polite">
                {position} of {pending.length}
              </span>
            )}
            {!gone && <span>Expires in {timeLeft(approval.expires_at, now)}</span>}
          </p>
        </div>
        <Button variant="ghost" size="sm" onClick={close}>
          Decide later
        </Button>
      </div>
      <div className="px-5 pt-3.5 pb-4 [@media(max-height:560px)]:pt-2.5">
        {gone && (
          <p
            role="alert"
            className="mb-3.5 flex items-center gap-2 rounded-md bg-yellow-tint px-3 py-2 font-medium text-yellow"
          >
            <Icon name="clock" />
            {approval.expires_at <= now
              ? "This request expired. Nothing was allowed."
              : "This request is no longer waiting."}
          </p>
        )}
        {/* A new request starts at the top, with nothing scrolled. */}
        <RequestDetails key={approval.id} approval={approval} />
        {run && !gone && short && <div className="mt-3.5">{explanation}</div>}
      </div>
    </Modal>
  );
}
