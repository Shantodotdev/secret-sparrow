import { useQuery } from "@tanstack/react-query";
import { useRef, useState, type ReactNode } from "react";
import { api, type RuleInfo } from "../../lib/api";
import { count, dateTime } from "../../lib/format";
import { useFocusAfterRemoval } from "../../lib/hooks";
import { rulesQuery } from "../../lib/queries";
import { visibleCommand, visibleText } from "../../lib/untrusted";
import { Badge } from "../badge";
import { Button } from "../button";
import { ConfirmDialog } from "../confirm-dialog";
import { EmptyState } from "../empty-state";
import { ErrorState } from "../error-state";
import { RelativeTime } from "../relative-time";
import { SkeletonPanel } from "../skeleton";
import { StageLabel } from "./stage-label";
import { rootName, rootPath, scopeCommand, shortCommand } from "./wording";

function Fact({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="min-w-0">
      <dt className="text-xs text-muted">{label}</dt>
      <dd className="truncate text-sm">{children}</dd>
    </div>
  );
}

function RuleRow({ rule, onRevoke }: { rule: RuleInfo; onRevoke: () => void }) {
  const { words, exact } = scopeCommand(rule.command);
  const keys = rule.keys.map(visibleText).join(", ");

  return (
    <li className="@container border-t border-line px-4.5 py-3.5 first:border-t-0">
      <div className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1">
            <span className="max-w-full truncate font-semibold">
              {visibleText(rule.project_name)}
            </span>
            <StageLabel stage={rule.stage} />
            {rule.unmasked && <Badge tone="red">Output not masked</Badge>}
          </div>
          <p
            title={visibleCommand(words)}
            className="mt-1.5 line-clamp-2 font-mono text-sm wrap-anywhere"
          >
            {shortCommand(words)}
          </p>
          <p className="text-xs text-muted">
            {exact ? "Only this exact command" : "With any further arguments"}
          </p>
        </div>
        <Button size="sm" onClick={onRevoke}>
          Revoke
        </Button>
      </div>
      <dl className="mt-3 grid grid-cols-2 gap-x-6 gap-y-2 @xl:grid-cols-[minmax(0,2fr)_repeat(3,minmax(0,1fr))]">
        <Fact label="Folder">
          <span title={visibleText(rootPath(rule.root))}>{rootName(rule.root)}</span>
        </Fact>
        <Fact label="Keys">
          <span title={keys}>{count(rule.keys.length, "key")}</span>
        </Fact>
        <Fact label="Last used">
          {rule.last_used_at === null ? "Never" : <RelativeTime at={rule.last_used_at} />}
        </Fact>
        <Fact label="Expires">
          {rule.expires_at === null ? (
            "Never"
          ) : (
            <span title={dateTime(rule.expires_at)}>
              <RelativeTime at={rule.expires_at} />
            </span>
          )}
        </Fact>
      </dl>
    </li>
  );
}

/** Saved decisions, each with a way to take it back. */
export function RuleList() {
  const { data, error, refetch } = useQuery(rulesQuery);
  const [chosen, setChosen] = useState<RuleInfo | null>(null);
  const [open, setOpen] = useState(false);
  const list = useRef<HTMLUListElement>(null);
  const remove = useFocusAfterRemoval(data?.map((rule) => rule.id) ?? [], (index) => {
    const buttons = list.current?.querySelectorAll("button");
    const next = buttons?.[Math.min(index, buttons.length - 1)];
    (next ?? document.querySelector("h1"))?.focus();
  });

  if (error) return <ErrorState error={error} onRetry={() => void refetch()} />;
  if (!data) return <SkeletonPanel rows={4} />;

  return (
    <>
      {data.length === 0 ? (
        <div className="panel">
          <EmptyState icon="shield-check" title="No saved rules" />
        </div>
      ) : (
        <ul ref={list} className="panel">
          {data.map((rule) => (
            <RuleRow
              key={rule.id}
              rule={rule}
              onRevoke={() => {
                setChosen(rule);
                setOpen(true);
              }}
            />
          ))}
        </ul>
      )}
      <ConfirmDialog
        open={open}
        onClose={() => setOpen(false)}
        title="Revoke this rule?"
        confirmLabel="Revoke"
        danger
        onConfirm={() =>
          chosen && remove(chosen.id, () => api.call("revoke_rule", { id: chosen.id }))
        }
      >
        {chosen && (
          <span className="wrap-anywhere">
            {shortCommand(scopeCommand(chosen.command).words)} in {visibleText(chosen.project_name)}{" "}
            will ask again.
          </span>
        )}
      </ConfirmDialog>
    </>
  );
}
