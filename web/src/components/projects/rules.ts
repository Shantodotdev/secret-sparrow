/*
 * The limits the agent puts on names and values (`ssp-core`, `model/env.rs`), checked here so a
 * form can say what is wrong before it sends anything. The agent checks them again.
 */

export const MAX_STAGES = 20;
export const MAX_VALUE_BYTES = 64 * 1024;

const PRODUCTION = ["prod", "production", "live"];

const RESERVED = [
  "PATH",
  "BASH_ENV",
  "ENV",
  "SHELLOPTS",
  "BASHOPTS",
  "IFS",
  "PS4",
  "PROMPT_COMMAND",
  "HOME",
];

/** A stage with this name is approved every time and cannot be unprotected. */
export function isProduction(stage: string): boolean {
  return PRODUCTION.includes(stage);
}

/** Why a key cannot have this name, or null. */
export function keyNameProblem(name: string): string | null {
  if (name.length > 128 || !/^[A-Za-z_][A-Za-z0-9_]*$/.test(name)) {
    return "Use letters, digits and underscores, not starting with a digit.";
  }
  if (name.startsWith("LD_") || name.startsWith("DYLD_") || RESERVED.includes(name)) {
    return `${name} is reserved by the system.`;
  }

  return null;
}

/** Why a project id or a stage name is not accepted, or null. */
export function slugProblem(text: string): string | null {
  return /^[a-z0-9][a-z0-9._-]{0,63}$/.test(text)
    ? null
    : "Use lowercase letters, digits, dashes, dots or underscores.";
}

/** Why a value cannot be stored, or null. */
export function valueProblem(value: string): string | null {
  if (value.includes("\0")) return "The value contains a zero byte.";

  return new TextEncoder().encode(value).length > MAX_VALUE_BYTES
    ? "The value is longer than 64 KiB."
    : null;
}

/** The id a name suggests: lowercase words joined by hyphens. */
export function idFrom(name: string): string {
  return name
    .toLowerCase()
    .replaceAll(/[^a-z0-9]+/g, "-")
    .replace(/^-/, "")
    .slice(0, 64)
    .replace(/-$/, "");
}
