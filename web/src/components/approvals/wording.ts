import type { Approval, ApprovalKind, CommandScope } from "../../lib/api";
import { count } from "../../lib/format";
import { visibleCommand, visibleText } from "../../lib/untrusted";

/** The last part of a path, or the whole text when it has none. */
export function baseName(path: string): string {
  return path.split("/").filter(Boolean).at(-1) ?? path;
}

/** The repository or folder a rule is tied to, without the git directory. */
export function rootPath(root: string): string {
  return root.replace(/\/\.git\/?$/, "");
}

/** The name of the folder a rule is tied to. */
export function rootName(root: string): string {
  return visibleText(baseName(rootPath(root)));
}

/** A command with the program's name in place of its path, for short sentences. */
export function shortCommand(command: string[]): string {
  const [program, ...rest] = command;

  return program === undefined ? "" : visibleCommand([baseName(program), ...rest]);
}

/** The words a saved decision covers. */
export function scopeCommand(scope: CommandScope): { words: string[]; exact: boolean } {
  return "exactly" in scope
    ? { words: scope.exactly, exact: true }
    : { words: scope.starts_with, exact: false };
}

/** "bun run dev, with any further arguments" or "only this exact command". */
export function scopeText(scope: CommandScope): string {
  const { words, exact } = scopeCommand(scope);

  return exact ? "only this exact command" : `${shortCommand(words)}, with any further arguments`;
}

/** What the longer choices would cover, in one sentence. */
export function coverText(scope: CommandScope, root: string): string {
  return `Allowing for 8 hours or always covers ${scopeText(scope)}, in ${rootName(root)}.`;
}

/** Every key an import carries. */
export function importCount(kind: Extract<ApprovalKind, { import: unknown }>): number {
  const { added, changed, unchanged } = kind.import;

  return added.length + changed.length + unchanged;
}

/** What is asked, such as "Run a command with 4 keys". */
export function approvalTitle(approval: Approval): string {
  const { kind } = approval;

  return "run" in kind
    ? `Run a command with ${count(kind.run.keys.length, "key")}`
    : `Store ${count(importCount(kind), "key")} from an env file`;
}

/** Protected stages, and any stage called prod, are drawn as a warning. */
export function isDangerStage(stage: string, isProtected: boolean): boolean {
  return isProtected || stage.toLowerCase() === "prod";
}

/** "9:05" left until `at`, never negative. */
export function timeLeft(at: number, now: number): string {
  const seconds = Math.max(0, Math.ceil((at - now) / 1000));
  const minutes = Math.floor(seconds / 60);

  return `${minutes}:${String(seconds % 60).padStart(2, "0")}`;
}
