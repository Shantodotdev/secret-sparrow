import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../../lib/api";
import { reportError } from "../../lib/errors";
import { autostartQuery } from "../../lib/queries";
import { Switch } from "../switch";
import { Group, Loaded, Row } from "./parts";

function Startup({ enabled }: { enabled: boolean }) {
  const queries = useQueryClient();

  const change = (next: boolean) => {
    queries.setQueryData(autostartQuery.queryKey, next);
    api.call("set_autostart", { enabled: next }).catch((error: unknown) => {
      queries.setQueryData(autostartQuery.queryKey, !next);
      reportError(error);
    });
  };

  return (
    <Group title="Startup">
      <Row label="Start when you log in">
        <Switch label="Start when you log in" checked={enabled} onChange={change} />
      </Row>
    </Group>
  );
}

export function AppSettings() {
  const autostart = useQuery(autostartQuery);

  return (
    <Loaded query={autostart} skeleton={[1]}>
      {(enabled) => <Startup enabled={enabled} />}
    </Loaded>
  );
}
