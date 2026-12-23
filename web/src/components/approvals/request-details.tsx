import type { ReactNode } from "react";
import type { Approval } from "../../lib/api";
import { count } from "../../lib/format";
import { visibleCommand, visibleText } from "../../lib/untrusted";
import { ScrollBox } from "./command-box";
import { KeyChips } from "./key-chips";
import { StageLabel } from "./stage-label";
import { rootPath } from "./wording";

function Part({ label, children }: { label: string; children: ReactNode }) {
  return (
    <section className="min-w-0">
      <h3 className="mb-1.5 section-label">{label}</h3>
      {children}
    </section>
  );
}

/** Everything a decision rests on, in the order it matters: what runs, then what it gets. */
export function RequestDetails({ approval }: { approval: Approval }) {
  const { kind, caller } = approval;

  return (
    <div className="grid grid-cols-1 gap-3.5 [@media(max-height:560px)]:gap-2.5">
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <span className="min-w-0 truncate font-medium">{visibleText(approval.project_name)}</span>
        <StageLabel stage={approval.stage} protected={approval.protected} />
      </div>

      {"run" in kind && (
        <Part label="Command">
          <ScrollBox
            label="Command"
            text={visibleCommand(kind.run.command)}
            className="max-h-28 [@media(max-height:560px)]:max-h-16"
          />
        </Part>
      )}

      {"run" in kind ? (
        <Part label={`Keys (${kind.run.keys.length})`}>
          <KeyChips names={kind.run.keys} fresh={kind.run.new_keys} />
          {kind.run.new_keys.length > 0 && (
            <p className="mt-1.5 text-sm text-yellow">
              {count(kind.run.new_keys.length, "key is", "keys are")} not in your earlier rule
            </p>
          )}
        </Part>
      ) : (
        <>
          {kind.import.program && (
            <p className="text-yellow">
              Asked by another program, not by ssp:{" "}
              <code className="break-all">{kind.import.program}</code>
            </p>
          )}
          {kind.import.new_project && (
            <p className="text-yellow">
              This adds a new project
              {kind.import.origin && (
                <>
                  {" "}
                  for every checkout of <code className="break-all">{kind.import.origin}</code>
                </>
              )}
            </p>
          )}
          <Part label={`New (${kind.import.added.length})`}>
            <KeyChips names={kind.import.added} />
          </Part>
          <Part label={`Changed (${kind.import.changed.length})`}>
            <KeyChips names={kind.import.changed} />
          </Part>
          <p className="text-sm text-muted">{count(kind.import.unchanged, "key")} unchanged</p>
        </>
      )}

      <Part label="Working folder">
        <ScrollBox
          label="Working folder"
          text={visibleText(approval.folder)}
          className="max-h-16"
        />
        {"run" in kind && rootPath(kind.run.root) !== approval.folder && (
          <p className="mt-1 text-xs text-muted">
            Part of{" "}
            <span className="font-mono wrap-anywhere">{visibleText(rootPath(kind.run.root))}</span>
          </p>
        )}
      </Part>

      <Part label="Asked by">
        <ScrollBox
          label="Asking program"
          text={visibleText(caller.program ?? "A program that cannot be identified")}
          className="max-h-16"
        />
        <p className="mt-1 mb-1.5 text-xs text-muted">Process {caller.pid}</p>
        {caller.command.length > 0 && (
          <ScrollBox
            label="Command of the asking program"
            text={visibleCommand(caller.command)}
            className="max-h-16"
          />
        )}
      </Part>
    </div>
  );
}
