import { Link } from "@tanstack/react-router";
import { buttonClass } from "../button";
import { UnlockForm } from "../unlock-form";
import { GateFrame } from "./gate-frame";

/** Shows nothing about what is in the vault. */
export function LockScreen() {
  return (
    <GateFrame title="Locked">
      <UnlockForm />
      <Link to="/restore" className={`${buttonClass("ghost", "sm")} self-center text-muted!`}>
        Restore a backup
      </Link>
    </GateFrame>
  );
}
