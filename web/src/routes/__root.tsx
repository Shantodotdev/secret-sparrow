import { createRootRoute, Navigate, Outlet, useLocation } from "@tanstack/react-router";
import { AgentStopped } from "../components/gates/agent-stopped";
import { LockScreen } from "../components/gates/lock-screen";
import { Shell } from "../components/shell/shell";
import { Toasts } from "../components/toasts";
import { useAgent } from "../lib/agent-state";
import { useShortcutListener } from "../lib/shortcut-registry";

/** Chooses between the gate screens and the shell, in this order: agent, vault, lock. */
function Gates() {
  const { state } = useAgent();
  const { pathname } = useLocation();

  if (!state) return null;
  if (state.agent === "stopped") return <AgentStopped />;

  const { vault } = state.status;
  if (vault === "missing" && pathname !== "/welcome" && pathname !== "/restore") {
    return <Navigate to="/welcome" replace />;
  }
  if (vault === "damaged" && pathname !== "/restore") return <Navigate to="/restore" replace />;

  // The first run and a restore fill the window themselves, also once the vault is open.
  if (pathname === "/restore" || (pathname === "/welcome" && vault !== "locked")) return <Outlet />;

  return vault === "locked" ? <LockScreen /> : <Shell />;
}

function Root() {
  useShortcutListener();

  return (
    <>
      <Gates />
      <Toasts />
    </>
  );
}

export const Route = createRootRoute({ component: Root });
