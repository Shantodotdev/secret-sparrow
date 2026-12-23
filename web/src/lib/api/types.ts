import type { Calls, Done, Id, ProtoError, SecretText, Status } from "./bindings";

export type * from "./bindings";

/** What a copy did. The value itself never reaches the page. */
export type Copied = { clears_at: number };

/** Which files the system's picker offers. */
export type FileKind = "backup" | "env" | "items";

/** Whether the Claude Code guard hook is in the user's settings. */
export type HookStatus = { installed: boolean; settings_path: string };

/** Versions, and where the vault is. */
export type AppInfo = { version: string; vault_path: string };

/** Calls the agent answers for other programs, or that the app's own process makes. */
type NotForThePage =
  "hello" | "watch" | "list_keys" | "run_env" | "run_wait" | "offer_import" | "import_wait";

/** Calls that open a session. The app's process keeps the token and answers with nothing. */
type Opening = "create_vault" | "unlock" | "unlock_pin" | "unlock_security_key" | "restore_backup";

/** Calls the app's process answers itself. */
type AppCalls = {
  /** Copies a key's value and clears the clipboard later. */
  copy_key: { args: { id: Id }; reply: Copied };
  /** Copies a field of a personal item. */
  copy_field: { args: { id: Id; field: string }; reply: Copied };
  /** Copies an earlier password. */
  copy_past: { args: { id: Id; index: number }; reply: Copied };
  /** Copies the current one-time code. */
  copy_one_time_code: { args: { id: Id; field: string }; reply: Copied };
  /** Copies a value the page already shows, such as a generated password. */
  copy_text: { args: { text: SecretText }; reply: Copied };
  /** Opens the system's file picker. Null when the user cancels. */
  pick_file: { args: { kind: FileKind }; reply: string | null };
  /** Opens the system's folder picker. */
  pick_folder: { args: Record<string, never>; reply: string | null };
  /** Asks where to save the recovery kit. */
  pick_kit_path: { args: Record<string, never>; reply: string | null };
  autostart: { args: Record<string, never>; reply: boolean };
  set_autostart: { args: { enabled: boolean }; reply: Done };
  hook_status: { args: Record<string, never>; reply: HookStatus };
  install_hook: { args: Record<string, never>; reply: HookStatus };
  remove_hook: { args: Record<string, never>; reply: HookStatus };
  app_info: { args: Record<string, never>; reply: AppInfo };
};

/** Every command the page can use: its arguments and its answer. */
export type Commands = AppCalls & {
  [Name in Exclude<keyof Calls, NotForThePage>]: {
    args: Calls[Name]["args"];
    reply: Name extends Opening ? Done : Calls[Name]["reply"];
  };
};

/** The state of the agent as the page sees it: its status, or that it does not answer. */
export type AgentState = { agent: "running"; status: Status } | { agent: "stopped" };

/** The one way the page talks to the rest of the app. */
export type Api = {
  /** Runs a command. Rejects with an {@link ApiError}. */
  call<Name extends keyof Commands>(
    name: Name,
    args: Commands[Name]["args"],
  ): Promise<Commands[Name]["reply"]>;
  /** Calls back now and whenever the agent's state changes. Returns how to stop. */
  watch(onChange: (state: AgentState) => void): () => void;
};

/** A failed command, with the agent's code and a sentence for the user. */
export class ApiError extends Error {
  readonly code: ProtoError["code"];
  readonly retryAt: number | null;

  constructor(error: ProtoError) {
    super(error.message);
    this.name = "ApiError";
    this.code = error.code;
    this.retryAt = error.retry_at ?? null;
  }
}
