import { useAgent } from "../../lib/agent-state";
import { Button } from "../button";
import { GateFrame } from "./gate-frame";

export function AgentStopped() {
  const { retry } = useAgent();

  return (
    <GateFrame title="The agent is not running">
      <p className="mb-5 text-center text-soft">Secret Sparrow needs its background agent.</p>
      <Button variant="primary" icon="refresh" autoFocus onClick={retry}>
        Try again
      </Button>
    </GateFrame>
  );
}
