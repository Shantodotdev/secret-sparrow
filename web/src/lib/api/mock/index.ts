import type {
  ActivityEvent,
  EnvImportKey,
  EnvSource,
  FieldKind,
  Generated,
  ItemSummary,
  Proof,
  Report,
  ReportItem,
  Status,
  Strength,
} from "../bindings";
import { ApiError, type AgentState, type Api, type Commands } from "../types";
import {
  emptyVault,
  longVault,
  mockFingerprint,
  mockKey,
  MOCK_PASSWORD,
  MOCK_PIN,
  newId,
  normalVault,
  type MockItem,
  type MockProject,
  type MockVault,
} from "./data";

/**
 * Which situation the mock starts in. Open the page with `?scenario=<name>` to choose one; it is
 * kept until another is chosen. `&delay=<ms>` slows every answer down to show the skeletons.
 */
const SCENARIOS = {
  normal: normalVault,
  empty: emptyVault,
  long: longVault,
  /** Normal, but everything is locked. */
  locked: normalVault,
  /** Normal, but personal items are locked. */
  "personal-locked": normalVault,
  /** No vault yet: the first run. */
  missing: emptyVault,
  damaged: emptyVault,
  /** The first unlock reports an older vault. */
  rollback: normalVault,
  /** Every command after the unlock fails. */
  errors: normalVault,
  /** The agent does not run. */
  stopped: emptyVault,
} as const;

type Scenario = keyof typeof SCENARIOS;
type Handlers = {
  [Name in keyof Commands]: (args: Commands[Name]["args"]) => Commands[Name]["reply"];
};

function option(name: string, fallback: string): string {
  const chosen = new URLSearchParams(window.location.search).get(name);
  if (chosen !== null) sessionStorage.setItem(`mock-${name}`, chosen);
  return chosen ?? sessionStorage.getItem(`mock-${name}`) ?? fallback;
}

const requested = option("scenario", "normal");
const scenario: Scenario = requested in SCENARIOS ? (requested as Scenario) : "normal";
const delay = Number(option("delay", "0"));

const vault: MockVault = SCENARIOS[scenario]();
const watchers = new Set<(state: AgentState) => void>();
let rollbackPending = scenario === "rollback";
let wrongPins = 0;
let masterPassword = MOCK_PASSWORD;
let drillDue = scenario === "normal";

const status: Status = {
  version: "0.1.0",
  revision: 1,
  vault:
    scenario === "missing"
      ? "missing"
      : scenario === "damaged"
        ? "damaged"
        : scenario === "locked" || scenario === "rollback"
          ? "locked"
          : "open",
  personal_open: !["missing", "damaged", "locked", "rollback", "personal-locked"].includes(
    scenario,
  ),
  pin_ready: vault.hasPin && scenario !== "rollback",
  security_key_ready: false,
  quick_unlock_until: Date.now() + 20 * 3_600_000,
  env_locks_at: Date.now() + 8 * 3_600_000,
  personal_locks_at: Date.now() + 10 * 60_000,
  retry_at: null,
  waiting: vault.approvals.length,
  unlock_wanted: false,
};

function state(): AgentState {
  return scenario === "stopped"
    ? { agent: "stopped" }
    : { agent: "running", status: { ...status, waiting: vault.approvals.length } };
}

function changed() {
  status.revision += 1;
  for (const watcher of watchers) watcher(state());
}

function fail(code: ApiError["code"], message: string, retry_at?: number): never {
  throw new ApiError({ code, message, retry_at });
}

function record(event: ActivityEvent, detail: string | null = null) {
  vault.activity.unshift({
    id: newId(),
    at: Date.now(),
    event,
    project: null,
    stage: null,
    command: [],
    folder: null,
    keys: [],
    program: null,
    detail,
  });
}

function open(how: string) {
  wrongPins = 0;
  Object.assign(status, { vault: "open", personal_open: true, pin_ready: vault.hasPin });
  record("unlocked", how);
  changed();
  return {};
}

function checkPassword(password: string) {
  if (password !== masterPassword) fail("wrong_credentials", "The master password is wrong.");
}

function checkProof(proof: Proof | null) {
  if (proof === null) fail("needs_proof", "Confirm that it is you.");
  if ("password" in proof) checkPassword(proof.password);
  else if ("pin" in proof && proof.pin !== MOCK_PIN) fail("wrong_credentials", "The PIN is wrong.");
}

function project(id: string): MockProject {
  return (
    vault.projects.find((entry) => entry.id === id) ?? fail("not_found", "The project is gone.")
  );
}

function item(id: string): MockItem {
  if (!status.personal_open) fail("personal_locked", "Personal items are locked.");
  return vault.items.find((entry) => entry.id === id) ?? fail("not_found", "The item is gone.");
}

const secretKinds: FieldKind[] = ["password", "number", "totp", "note"];
const valueOf = (entry: MockItem, id: string) =>
  entry.fields.find((field) => field.id === id)?.value ?? "";
const host = (url: string) => (URL.canParse(url) ? new URL(url).hostname : url);

function subtitle(entry: MockItem): string {
  if (entry.kind === "card") return `•••• ${valueOf(entry, "number").slice(-4)}`;
  return valueOf(entry, "username") || valueOf(entry, "email");
}

function summary(entry: MockItem): ItemSummary {
  return {
    id: entry.id,
    kind: entry.kind,
    title: entry.title,
    subtitle: subtitle(entry),
    hosts: entry.fields.filter((field) => field.kind === "url").map((field) => host(field.value)),
    tags: entry.tags,
    favorite: entry.favorite,
    has_one_time_code: entry.fields.some((field) => field.kind === "totp" && field.value !== ""),
    updated_at: entry.updated_at,
  };
}

function strength(password: string): Strength {
  const kinds = [/[a-z]/, /[A-Z]/, /\d/, /[^\w\s]/].filter((kind) => kind.test(password)).length;
  const score = Math.min(4, Math.floor((password.length * (kinds + 1)) / 14));
  return {
    score,
    crack_time: ["instantly", "in minutes", "in days", "in years", "in centuries"][score]!,
    advice: score < 3 ? "Add another word or two. Uncommon words are better." : null,
  };
}

function report(): Report {
  const logins = vault.items.slice(0, 200).filter((entry) => valueOf(entry, "password") !== "");
  const asItem = (entry: MockItem): ReportItem => ({
    id: entry.id,
    title: entry.title,
    subtitle: subtitle(entry),
  });
  const groups = Map.groupBy(logins, (entry) => valueOf(entry, "password"));

  return {
    checked: logins.length,
    weak: logins
      .map((entry) => ({ item: asItem(entry), strength: strength(valueOf(entry, "password")) }))
      .filter((entry) => entry.strength.score < 3),
    reused: [...groups.values()]
      .filter((group) => group.length > 1)
      .map((group) => group.map(asItem)),
  };
}

function envLines(source: EnvSource): [string, string][] {
  const text =
    "text" in source
      ? source.text
      : 'DATABASE_URL="postgres://demo:invented@localhost:5432/other"\nPORT=3000\nNEW_FLAG=on\nSENTRY_DSN=invented-sentry-address-1\nLD_PRELOAD=/tmp/x.so';
  return text
    .split("\n")
    .map((line) => /^\s*(?:export\s+)?([A-Za-z_]\w*)\s*=\s*(.*)$/.exec(line))
    .filter((match) => match !== null)
    .map((match) => [match[1]!, match[2]!.trim().replace(/^(["'])(.*)\1$/, "$2")]);
}

function random(characters: string, length: number): string {
  const numbers = crypto.getRandomValues(new Uint32Array(length));
  return [...numbers].map((number) => characters[number % characters.length]).join("");
}

function generated(value: string): Generated {
  return { value, strength: strength(value) };
}

const copied = () => ({ clears_at: Date.now() + vault.settings.clipboard_seconds * 1_000 });
let autostart = true;
let hook = false;
const hookStatus = () => ({ installed: hook, settings_path: "/home/demo/.claude/settings.json" });

const handlers: Handlers = {
  create_vault: ({ password }) => {
    masterPassword = password;
    record("settings_changed", "Vault created");
    return open("Master password");
  },
  unlock: ({ password, accept_rollback }) => {
    checkPassword(password);
    if (rollbackPending && !accept_rollback) {
      fail("rollback", "This vault is older than the last one seen on this device.");
    }
    rollbackPending = false;
    return open("Master password");
  },
  unlock_pin: ({ pin }) => {
    if (pin === MOCK_PIN) return open("PIN");
    wrongPins += 1;
    if (wrongPins >= 3) {
      status.pin_ready = false;
      changed();
      fail("needs_password", "Three wrong PINs. Enter the master password.");
    }
    return fail("wrong_credentials", "The PIN is wrong.");
  },
  unlock_security_key: () => fail("device", "No security key is connected."),
  restore_backup: ({ password }) => {
    checkPassword(password);
    Object.assign(vault, normalVault());
    return open("Restored backup");
  },
  lock: () => {
    Object.assign(status, { vault: "locked", personal_open: false });
    record("locked", "Locked by you");
    changed();
    return {};
  },
  status: () => ({ ...status, waiting: vault.approvals.length }),

  touch: () => {
    if (status.personal_open) status.personal_locks_at = Date.now() + 10 * 60_000;
    return {};
  },
  change_password: ({ current, new: password }) => {
    checkPassword(current);
    masterPassword = password;
    return {};
  },
  set_pin: ({ password, pin }) => {
    checkPassword(password);
    if (!/^\d{4,12}$/.test(pin)) fail("invalid", "A PIN has 4 to 12 digits.");
    vault.hasPin = true;
    status.pin_ready = true;
    changed();
    return {};
  },
  remove_pin: () => {
    vault.hasPin = false;
    status.pin_ready = false;
    changed();
    return {};
  },
  add_security_key: ({ password }) => {
    checkPassword(password);
    return fail("device", "No security key is connected.");
  },
  remove_security_key: () => {
    vault.hasSecurityKey = false;
    changed();
    return {};
  },
  save_recovery_kit: ({ password }) => {
    if (password !== null) checkPassword(password);
    return {};
  },
  drill_done: () => {
    drillDue = false;
    changed();
    return {};
  },

  overview: () => {
    const passwords = status.personal_open ? report() : null;
    return {
      projects: vault.projects.length,
      env_keys: vault.projects.reduce((total, entry) => total + entry.keys.length, 0),
      items: vault.items.length,
      weak_passwords: passwords?.weak.length ?? null,
      reused_passwords: passwords?.reused.reduce((total, group) => total + group.length, 0) ?? null,
      last_backup_at: vault.lastBackupAt,
      drill_due: drillDue,
      has_pin: vault.hasPin,
      has_security_key: vault.hasSecurityKey,
      secret_key_place: "keyring",
    };
  },
  projects: () => vault.projects.map(projectSummary),
  project: ({ id }) => {
    const entry = project(id);
    return {
      ...entry,
      stages: stageSummaries(entry),
      keys: entry.keys.map(({ value: _, ...key }) => key),
    };
  },
  add_project: ({ id, name, origin, stages }) => {
    if (vault.projects.some((entry) => entry.id === id)) fail("conflict", "That id is taken.");
    const entry: MockProject = {
      id,
      name,
      origin,
      stages: stages.map((stage) => ({ name: stage, protected: stage === "prod" })),
      keys: [],
      runs: [],
      created_at: Date.now(),
    };
    vault.projects.push(entry);
    changed();
    return projectSummary(entry);
  },
  update_project: ({ id, name, origin, stages }) => {
    const entry = project(id);
    const kept = new Set(stages.map((stage) => stage.name));
    Object.assign(entry, {
      name,
      origin,
      stages,
      keys: entry.keys.filter((key) => kept.has(key.stage)),
    });
    changed();
    return {};
  },
  delete_project: ({ id }) => {
    vault.projects = vault.projects.filter((entry) => entry.id !== id);
    changed();
    return {};
  },
  save_key: ({ project: id, stage, name, value, note, create }) => {
    const entry = project(id);
    const current = entry.keys.find((key) => key.stage === stage && key.name === name);
    if (create && current) fail("conflict", `${name} already exists in ${stage}.`);
    if (!/^[A-Za-z_]\w*$/.test(name)) {
      fail("invalid", "A key name has only letters, digits and underscores.");
    }
    const saved = mockKey(stage, name, value ?? current?.value ?? "", 0, note);
    if (current) {
      const rotated_at = value === null ? current.rotated_at : Date.now();
      Object.assign(current, saved, { id: current.id, created_at: current.created_at, rotated_at });
    } else {
      entry.keys.push({ ...saved, created_at: Date.now() });
    }
    changed();
    return {};
  },
  delete_key: ({ id }) => {
    for (const entry of vault.projects) entry.keys = entry.keys.filter((key) => key.id !== id);
    changed();
    return {};
  },
  reveal_key: ({ id }) => ({
    value:
      vault.projects.flatMap((entry) => entry.keys).find((key) => key.id === id)?.value ??
      fail("not_found", "The key is gone."),
  }),
  preview_env_import: ({ project: id, stage, source }) => ({
    keys: envLines(source).map(([name, value]): EnvImportKey => {
      const current = project(id).keys.find((key) => key.stage === stage && key.name === name);
      return {
        name,
        change: !current ? "added" : current.value === value ? "unchanged" : "changed",
        length: value.length,
        fingerprint: mockFingerprint(value),
        current_fingerprint: current?.fingerprint ?? null,
        problem: name.startsWith("LD_") ? `${name} is reserved by the system` : null,
      };
    }),
    skipped_lines: [],
  }),
  import_env: ({ project: id, stage, source, keys }) => {
    const entry = project(id);
    const chosen = envLines(source).filter(([name]) => keys.includes(name));
    for (const [name, value] of chosen) {
      entry.keys = entry.keys.filter((key) => key.stage !== stage || key.name !== name);
      entry.keys.push(mockKey(stage, name, value, 0));
    }
    changed();
    return { project: id, added: chosen.length, changed: 0, unchanged: 0 };
  },

  items: () => {
    if (!status.personal_open) fail("personal_locked", "Personal items are locked.");
    return vault.items.map(summary);
  },
  item: ({ id }) => {
    const entry = item(id);
    return {
      ...entry,
      fields: entry.fields.map((field) => ({
        ...field,
        value: secretKinds.includes(field.kind) ? null : field.value,
        empty: field.value === "",
      })),
      history: entry.history.map(({ value: _, ...past }) => past),
    };
  },
  save_item: ({ id, fields, ...rest }) => {
    const current = id === null ? null : item(id);
    const saved: MockItem = {
      ...rest,
      id: id ?? newId(),
      fields: fields.map((field) => ({
        ...field,
        value: field.value ?? (current ? valueOf(current, field.id) : ""),
      })),
      history: current?.history ?? [],
      created_at: current?.created_at ?? Date.now(),
      updated_at: Date.now(),
    };
    if (current) vault.items[vault.items.indexOf(current)] = saved;
    else vault.items.push(saved);
    changed();
    return { id: saved.id };
  },
  delete_item: ({ id }) => {
    vault.items = vault.items.filter((entry) => entry.id !== id);
    changed();
    return {};
  },
  set_favorite: ({ id, favorite }) => {
    item(id).favorite = favorite;
    changed();
    return {};
  },
  reveal_field: ({ id, field }) => ({ value: valueOf(item(id), field) }),
  reveal_past: ({ id, index }) => ({ value: item(id).history[index]?.value ?? "" }),
  one_time_code: ({ id }) => {
    item(id);
    const step = Math.floor(Date.now() / 30_000);
    const code = String((step * 7_919) % 1_000_000).padStart(6, "0");
    return { code, valid_until: (step + 1) * 30_000, period: 30 };
  },
  report: () => {
    if (!status.personal_open) fail("personal_locked", "Personal items are locked.");
    return report();
  },
  strength: ({ password }) => strength(password),
  generate: (spec) => {
    if ("words" in spec) {
      const words = ["amber", "willow", "comet", "lantern", "harbor", "velvet", "maple", "orbit"];
      const chosen = [...crypto.getRandomValues(new Uint32Array(spec.words.words))]
        .map((number) => words[number % words.length]!)
        .map((word) => (spec.words.capitalize ? word[0]!.toUpperCase() + word.slice(1) : word));
      if (spec.words.add_digit) chosen[0] += "7";
      return generated(chosen.join(spec.words.separator));
    }
    const { lowercase, uppercase, digits, symbols, length } = spec.characters;
    const characters =
      (lowercase ? "abcdefghijkmnpqrstuvwxyz" : "") +
      (uppercase ? "ABCDEFGHJKLMNPQRSTUVWXYZ" : "") +
      (digits ? "23456789" : "") +
      (symbols ? "!@#$%^&*-_=+?" : "");
    if (characters === "") fail("invalid", "Choose at least one kind of character.");
    return generated(random(characters, length));
  },
  preview_item_import: () => ({
    logins: 214,
    notes: 18,
    cards: 3,
    identities: 1,
    duplicates: 2,
    skipped: [{ title: "Office server", reason: "SSH keys are not supported yet" }],
  }),
  import_items: () => {
    record("imported", "236 items");
    changed();
    return {
      added: 234,
      duplicates: 2,
      skipped: [{ title: "Office server", reason: "SSH keys are not supported yet" }],
      shredded: false,
    };
  },
  export: ({ folder, proof }) => {
    checkProof(proof);
    record("exported", folder);
    return {
      files: [`${folder}/secret-sparrow.kdbx`, `${folder}/secret-sparrow.json.age`],
      items: vault.items.length,
      env_values: 16,
    };
  },

  approvals: () => vault.approvals,
  decide: ({ id, decision, proof }) => {
    const request = vault.approvals.find((entry) => entry.id === id);
    if (!request) return fail("not_found", "This request is no longer waiting.");
    if (request.protected && decision !== "deny") checkProof(proof);
    vault.approvals = vault.approvals.filter((entry) => entry.id !== id);
    if ("run" in request.kind && (decision === "always" || decision === "eight_hours")) {
      vault.rules.unshift({
        id: newId(),
        project: request.project,
        project_name: request.project_name,
        stage: request.stage,
        command: request.kind.run.scope,
        root: request.kind.run.root,
        keys: request.kind.run.keys,
        unmasked: request.kind.run.unmasked,
        created_at: Date.now(),
        expires_at: decision === "always" ? null : Date.now() + 8 * 3_600_000,
        last_used_at: Date.now(),
      });
    }
    record(decision === "deny" ? "run_denied" : "run_allowed");
    changed();
    return {};
  },
  rules: () => vault.rules,
  revoke_rule: ({ id }) => {
    vault.rules = vault.rules.filter((rule) => rule.id !== id);
    changed();
    return {};
  },
  activity: ({ before, limit }) =>
    vault.activity.filter((entry) => before === null || entry.at < before).slice(0, limit),

  settings: () => vault.settings,
  update_settings: ({ settings }) => {
    if (settings.personal_idle_minutes > settings.env_idle_minutes) {
      fail("invalid", "Personal items cannot stay open longer than the rest of the vault.");
    }
    vault.settings = settings;
    changed();
    return {};
  },
  back_up_now: ({ folder }) => {
    const target = folder ?? vault.settings.backup_folder;
    if (target === null) return fail("invalid", "Choose a backup folder first.");
    vault.settings.backup_folder = target;
    vault.lastBackupAt = Date.now();
    record("backed_up", target);
    changed();
    return { path: `${target}/secret-sparrow-20261223-101500.ssv`, at: vault.lastBackupAt };
  },
  copies: () => vault.copies,
  restore_copy: ({ password }) => {
    checkPassword(password);
    record("restored");
    changed();
    return {};
  },

  copy_key: copied,
  copy_field: copied,
  copy_past: copied,
  copy_one_time_code: copied,
  copy_text: copied,
  pick_file: ({ kind }) =>
    ({
      backup: "/home/demo/Backups/secret-sparrow-20261220-090000.ssv",
      env: "/home/demo/code/lantern-shop/.env",
      items: "/home/demo/Downloads/export.1pux",
    })[kind],
  pick_folder: () => "/home/demo/Backups",
  pick_kit_path: () => "/home/demo/Documents/secret-sparrow-recovery-kit.pdf",
  autostart: () => autostart,
  set_autostart: ({ enabled }) => {
    autostart = enabled;
    return {};
  },
  hook_status: hookStatus,
  install_hook: () => {
    hook = true;
    return hookStatus();
  },
  remove_hook: () => {
    hook = false;
    return hookStatus();
  },
  app_info: () => ({
    version: "0.1.0",
    vault_path: "/home/demo/.local/share/secret-sparrow/vault.ssv",
  }),
};

/** A list row only: the keys and their values are left out, as the agent leaves them out. */
function projectSummary({ id, name, origin, created_at, ...entry }: MockProject) {
  return { id, name, origin, created_at, stages: stageSummaries(entry) };
}

function stageSummaries(entry: Pick<MockProject, "stages" | "keys">) {
  return entry.stages.map((stage) => ({
    ...stage,
    keys: entry.keys.filter((key) => key.stage === stage.name).length,
  }));
}

/** An app with invented data that behaves like the real one, for work on the screens. */
export const mockApi: Api = {
  async call(name, args) {
    await new Promise((resolve) => setTimeout(resolve, delay));
    if (scenario === "stopped") fail("io", "The background agent is not running.");
    if (scenario === "errors") fail("internal", "The agent could not finish the request.");

    return structuredClone(handlers[name](args));
  },
  watch(onChange) {
    watchers.add(onChange);
    queueMicrotask(() => onChange(state()));
    return () => watchers.delete(onChange);
  },
};
