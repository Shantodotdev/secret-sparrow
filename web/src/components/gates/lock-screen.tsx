import { Link } from "@tanstack/react-router";
import { useStatus } from "../../lib/agent-state";
import { buttonClass } from "../button";
import { Icon } from "../icon";
import { UnlockForm } from "../unlock-form";
import { GateFrame } from "./gate-frame";

/** Shows nothing about what is in the vault. */
export function LockScreen() {
  const { unlock_wanted } = useStatus();

  return (
    <GateFrame title="Locked">
      {unlock_wanted && (
        <p
          role="status"
          className="mb-4 flex items-center justify-center gap-2 rounded-md bg-yellow-tint px-3 py-2 text-sm text-yellow"
        >
          <Icon name="terminal" size={14} />A command is waiting for you
        </p>
      )}
      <UnlockForm />
      <Link to="/restore" className={`${buttonClass("ghost", "sm")} mt-1 self-center text-muted!`}>
        Restore from a backup
      </Link>
    </GateFrame>
  );
}
