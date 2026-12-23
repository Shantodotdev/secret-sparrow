import { useQueryClient, type QueryClient } from "@tanstack/react-query";
import { createContext, use, useEffect, useState, type ReactNode } from "react";
import { api, type AgentState, type Status } from "./api";
import { PERSONAL } from "./queries";
import { toast } from "./toast";
import { closeDialog } from "./ui-state";
import { closeUnlockRequest } from "./unlock-request";

type Agent = { state: AgentState | null; retry: () => void };

const AgentContext = createContext<Agent>({ state: null, retry: () => {} });

/** Drops or refreshes cached answers for a change from `previous` to `next`. */
function apply(queries: QueryClient, previous: Status | null, next: AgentState) {
  const status = next.agent === "running" ? next.status : null;

  if (!status || status.vault !== "open") {
    queries.clear();
    closeUnlockRequest();
    closeDialog();
    if (previous?.vault === "open") toast.clear();
    return;
  }

  if (previous?.personal_open && !status.personal_open) {
    queries.removeQueries({ queryKey: [PERSONAL] });
  }
  if (previous && previous.revision !== status.revision) {
    void queries.invalidateQueries();
  }
}

/** Follows the agent with one subscription and shares its state. */
export function AgentStateProvider({ children }: { children: ReactNode }) {
  const queries = useQueryClient();
  const [state, setState] = useState<AgentState | null>(null);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let previous: Status | null = null;

    return api.watch((next) => {
      apply(queries, previous, next);
      previous = next.agent === "running" ? next.status : null;
      setState(next);
    });
  }, [queries, attempt]);

  return (
    <AgentContext value={{ state, retry: () => setAttempt((count) => count + 1) }}>
      {children}
    </AgentContext>
  );
}

export const useAgent = () => use(AgentContext);

/** The agent's status. Only for screens inside the gates, where the agent is running. */
export function useStatus(): Status {
  const { state } = use(AgentContext);
  if (state?.agent !== "running") throw new Error("useStatus needs a running agent");

  return state.status;
}
