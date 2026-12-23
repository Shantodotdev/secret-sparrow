import { useQueryClient } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { useStatus } from "../lib/agent-state";
import { needsUnlock } from "../lib/errors";
import { Icon } from "./icon";
import { UnlockForm } from "./unlock-form";

type PersonalGateProps = {
  /** A failed personal read; one that unlocking fixes shows the unlock too. */
  error?: unknown;
  children: ReactNode;
};

/** Shows the unlock in place of personal items while they are locked. */
export function PersonalGate({ error, children }: PersonalGateProps) {
  const status = useStatus();
  const queries = useQueryClient();
  if (status.personal_open && !needsUnlock(error)) return children;

  return (
    <div className="flex h-full flex-col items-center justify-center overflow-y-auto p-6">
      <div className="flex w-full max-w-85 flex-col items-center gap-4 panel p-6">
        <span className="grid size-11 place-items-center rounded-full bg-blue-tint text-blue">
          <Icon name="lock" size={20} />
        </span>
        <h2 className="text-center">Personal items are locked</h2>
        <UnlockForm onUnlocked={() => void queries.invalidateQueries()} />
      </div>
    </div>
  );
}
