// Runs apart from the page and sees every message before it is encrypted for the app. Only the
// app's own commands and listening for the agent's state pass. Anything else is emptied, so the
// app refuses it and the caller gets an error instead of no answer.
(function () {
  "use strict";

  const COMMANDS = new Set([
    "agent_state",
    "status",
    "lock",
    "strength",
    "generate",
    "create_vault",
    "unlock",
    "unlock_pin",
    "unlock_security_key",
    "restore_backup",
    "touch",
    "change_password",
    "set_pin",
    "remove_pin",
    "add_security_key",
    "remove_security_key",
    "save_recovery_kit",
    "drill_done",
    "overview",
    "projects",
    "project",
    "add_project",
    "update_project",
    "delete_project",
    "save_key",
    "delete_key",
    "reveal_key",
    "preview_env_import",
    "import_env",
    "items",
    "item",
    "save_item",
    "delete_item",
    "set_favorite",
    "reveal_field",
    "reveal_past",
    "one_time_code",
    "report",
    "preview_item_import",
    "import_items",
    "export",
    "approvals",
    "decide",
    "rules",
    "revoke_rule",
    "activity",
    "settings",
    "update_settings",
    "back_up_now",
    "copies",
    "restore_copy",
    "copy_key",
    "copy_field",
    "copy_past",
    "copy_one_time_code",
    "copy_text",
    "pick_file",
    "pick_folder",
    "pick_kit_path",
    "autostart",
    "set_autostart",
    "hook_status",
    "install_hook",
    "remove_hook",
    "app_info",
  ]);
  const MAX_BYTES = 1.5 * 1024 * 1024;

  const isPlainObject = (value) =>
    typeof value === "object" &&
    value !== null &&
    Object.getPrototypeOf(value) === Object.prototype;

  const onlyHas = (value, keys) => Object.keys(value).every((key) => keys.includes(key));

  const isAllowed = (command, payload) => {
    if (!isPlainObject(payload)) return false;
    if (command === "plugin:event|listen") return payload.event === "agent-state";
    if (command === "plugin:event|unlisten") return payload.event === "agent-state";
    if (!COMMANDS.has(command)) return false;
    if (!onlyHas(payload, ["args"])) return false;

    return payload.args === undefined || isPlainObject(payload.args);
  };

  const fits = (payload) => new TextEncoder().encode(JSON.stringify(payload)).length <= MAX_BYTES;

  window.__TAURI_ISOLATION_HOOK__ = (message) => {
    const { cmd, callback, error, payload } = message;
    const allowed = isAllowed(cmd, payload) && fits(payload);

    // Options carry request headers, which no command here reads.
    return { cmd: allowed ? cmd : "refused", callback, error, payload: allowed ? payload : {} };
  };
})();
