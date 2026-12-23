import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import type { HookStatus } from "../../lib/api";
import { hookStatusQuery } from "../../lib/queries";
import { visibleText } from "../../lib/untrusted";
import { useCommand } from "../../lib/use-command";
import { Badge } from "../badge";
import { Button, buttonClass } from "../button";
import { Group, Loaded, Path, Row } from "./parts";

function Hook({ status }: { status: HookStatus }) {
  const queries = useQueryClient();
  const show = (next: HookStatus) => queries.setQueryData(hookStatusQuery.queryKey, next);
  const install = useCommand("install_hook", { onDone: show });
  const remove = useCommand("remove_hook", { onDone: show });

  return (
    <Group title="Claude Code guard hook">
      <Row
        label="Blocks commands that would show values"
        detail={<Path>{visibleText(status.settings_path)}</Path>}
      >
        <Badge tone={status.installed ? "green" : "neutral"}>
          {status.installed ? "Installed" : "Not installed"}
        </Badge>
        <Button
          size="sm"
          variant={status.installed ? "secondary" : "primary"}
          busy={install.busy || remove.busy}
          className="w-22"
          onClick={() => void (status.installed ? remove : install).run({})}
        >
          {status.installed ? "Remove" : "Install"}
        </Button>
      </Row>
      <p className="pt-3 text-sm text-muted">
        It catches mistakes. A program that means to read a value can still get around it.
      </p>
    </Group>
  );
}

export function AgentSettings() {
  const hook = useQuery(hookStatusQuery);

  return (
    <>
      <Loaded query={hook} skeleton={[2]}>
        {(status) => <Hook status={status} />}
      </Loaded>
      <Group title="How agents get values">
        <div className="pb-3">
          <pre className="rounded-md border border-line bg-field px-3 py-2.5 font-mono text-sm break-all whitespace-pre-wrap">
            ssp run --stage dev -- bun dev
          </pre>
          <p className="mt-2 text-sm text-muted">
            The command gets the values in its environment. A new command waits for your approval.
          </p>
        </div>
        <Row label="Approval rules">
          <Link to="/approvals/rules" className={buttonClass("secondary", "sm")}>
            View rules
          </Link>
        </Row>
      </Group>
    </>
  );
}
