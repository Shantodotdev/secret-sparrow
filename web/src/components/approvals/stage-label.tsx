import { visibleText } from "../../lib/untrusted";
import { Badge } from "../badge";
import { Icon } from "../icon";
import { isDangerStage } from "./wording";

type StageLabelProps = { stage: string; protected?: boolean };

/** A stage's name. prod and protected stages are red and carry a shield. */
export function StageLabel({ stage, protected: isProtected = false }: StageLabelProps) {
  const danger = isDangerStage(stage, isProtected);

  return (
    <Badge tone={danger ? "red" : "neutral"}>
      {danger && <Icon name="shield-alert" size={12} />}
      <span className="max-w-32 truncate">{visibleText(stage)}</span>
    </Badge>
  );
}
