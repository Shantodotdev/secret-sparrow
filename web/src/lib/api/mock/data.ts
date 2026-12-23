import type {
  ActivityEntry,
  Approval,
  CopyInfo,
  FieldKind,
  FieldView,
  ItemKind,
  MaskedKey,
  RuleInfo,
  RunRecord,
  Settings,
  Stage,
} from "../bindings";

/** Every value here is invented. None opens anything. */

export const MOCK_PASSWORD = "sparrow";
export const MOCK_PIN = "4821";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const now = Date.now();

let lastId = 0;

/** A new id in the agent's format. */
export function newId(): string {
  lastId += 1;
  return lastId.toString(16).padStart(32, "0");
}

export type MockKey = MaskedKey & { value: string };
export type MockProject = {
  id: string;
  name: string;
  origin: string | null;
  stages: Stage[];
  keys: MockKey[];
  runs: RunRecord[];
  created_at: number;
};
export type MockField = Omit<FieldView, "value" | "empty"> & { value: string };
export type MockItem = {
  id: string;
  kind: ItemKind;
  title: string;
  fields: MockField[];
  tags: string[];
  favorite: boolean;
  history: { field: string; label: string; value: string; replaced_at: number }[];
  created_at: number;
  updated_at: number;
};

export type MockVault = {
  projects: MockProject[];
  items: MockItem[];
  approvals: Approval[];
  rules: RuleInfo[];
  activity: ActivityEntry[];
  copies: CopyInfo[];
  settings: Settings;
  lastBackupAt: number | null;
  hasPin: boolean;
  hasSecurityKey: boolean;
};

const PREFIXES = ["sk_test_", "sk_live_", "ghp_", "whsec_", "pk_test_", "re_", "xoxb-"];

/** Equal values get equal fingerprints, and short ones get none, as in the agent. */
export function mockFingerprint(value: string): string | null {
  if ([...value].length < 12) return null;
  let hash = 0x811c9dc5;
  for (const character of value) {
    hash = Math.imul(hash ^ (character.codePointAt(0) ?? 0), 0x01000193) >>> 0;
  }
  return hash.toString(16).padStart(8, "0");
}

export function mockKey(stage: string, name: string, value: string, days = 20, note = ""): MockKey {
  return {
    id: newId(),
    stage,
    name,
    value,
    note,
    prefix: PREFIXES.find((prefix) => value.startsWith(prefix)) ?? null,
    length: [...value].length,
    fingerprint: mockFingerprint(value),
    created_at: now - (days + 60) * DAY,
    rotated_at: now - days * DAY,
    updated_at: now - days * DAY,
  };
}

const stages = (...names: string[]): Stage[] =>
  names.map((name) => ({ name, protected: name === "prod" }));

const field = (id: string, label: string, kind: FieldKind, value: string): MockField => ({
  id,
  label,
  kind,
  value,
});

type LoginOptions = { totp?: boolean; favorite?: boolean; tags?: string[]; days?: number };

function login(
  title: string,
  username: string,
  password: string,
  url: string,
  { totp = false, favorite = false, tags = [], days = 40 }: LoginOptions = {},
): MockItem {
  return {
    id: newId(),
    kind: "login",
    title,
    fields: [
      field("username", "Username", "text", username),
      field("password", "Password", "password", password),
      ...(totp ? [field("totp", "One-time code", "totp", "JBSWY3DPEHPK3PXP")] : []),
      field("url", "Website", "url", url),
      field("notes", "Notes", "note", ""),
    ],
    tags,
    favorite,
    history: totp
      ? [
          {
            field: "password",
            label: "Password",
            value: "older-invented-password",
            replaced_at: now - 200 * DAY,
          },
        ]
      : [],
    created_at: now - (days + 300) * DAY,
    updated_at: now - days * DAY,
  };
}

function approvals(): Approval[] {
  return [
    {
      id: newId(),
      kind: {
        run: {
          command: ["/home/demo/.bun/bin/bun", "run", "dev", "--host", "127.0.0.1"],
          keys: ["DATABASE_URL", "STRIPE_SECRET_KEY", "RESEND_API_KEY", "SESSION_SECRET"],
          scope: { starts_with: ["/home/demo/.bun/bin/bun", "run", "dev"] },
          root: "/home/demo/code/lantern-shop/.git",
          unmasked: false,
          new_keys: [],
        },
      },
      project: "lantern-shop",
      project_name: "Lantern Shop",
      stage: "dev",
      protected: false,
      caller: { pid: 48213, program: "/usr/bin/claude", command: ["claude"] },
      folder: "/home/demo/code/lantern-shop-checkout",
      asked_at: now - 20_000,
      expires_at: now + 9 * MINUTE,
    },
    {
      id: newId(),
      kind: {
        run: {
          command: ["/usr/bin/python3", "scripts/backfill.py", "--since", "2026-12-01"],
          keys: ["DATABASE_URL"],
          scope: { starts_with: ["/usr/bin/python3", "scripts/backfill.py"] },
          root: "/home/demo/code/lantern-shop/.git",
          unmasked: false,
          new_keys: [],
        },
      },
      project: "lantern-shop",
      project_name: "Lantern Shop",
      stage: "prod",
      protected: true,
      caller: { pid: 50102, program: "/usr/bin/zsh", command: ["zsh"] },
      folder: "/home/demo/code/lantern-shop",
      asked_at: now - 5_000,
      expires_at: now + 10 * MINUTE,
    },
  ];
}

const activity = (
  minutes: number,
  event: ActivityEntry["event"],
  rest: Partial<ActivityEntry> = {},
): ActivityEntry => ({
  id: newId(),
  at: now - minutes * MINUTE,
  event,
  project: null,
  stage: null,
  command: [],
  folder: null,
  keys: [],
  program: null,
  detail: null,
  ...rest,
});

export const DEFAULT_SETTINGS: Settings = {
  env_idle_minutes: 480,
  personal_idle_minutes: 10,
  quick_unlock_hours: 24,
  lock_on_screen_lock: true,
  lock_on_suspend: true,
  clipboard_seconds: 30,
  reveal_seconds: 30,
  backup_folder: "/home/demo/Backups",
};

export function emptyVault(): MockVault {
  return {
    projects: [],
    items: [],
    approvals: [],
    rules: [],
    activity: [activity(1, "unlocked")],
    copies: [],
    settings: { ...DEFAULT_SETTINGS, backup_folder: null },
    lastBackupAt: null,
    hasPin: false,
    hasSecurityKey: false,
  };
}

export function normalVault(): MockVault {
  const run = (minutes: number, stage: string, command: string[], keys: string[]): RunRecord => ({
    at: now - minutes * MINUTE,
    stage,
    command,
    folder: "/home/demo/code/lantern-shop",
    keys,
  });
  const shop: MockProject = {
    id: "lantern-shop",
    name: "Lantern Shop",
    origin: "github.com/demo/lantern-shop",
    stages: stages("dev", "staging", "prod"),
    created_at: now - 120 * DAY,
    keys: [
      mockKey("dev", "DATABASE_URL", "postgres://demo:invented@localhost:5432/shop", 12),
      mockKey("dev", "STRIPE_SECRET_KEY", "sk_test_invented51Hx9Qa7", 34, "Test mode account"),
      mockKey("dev", "RESEND_API_KEY", "re_invented_4kd8s02k", 34),
      mockKey("dev", "SESSION_SECRET", "invented-session-secret-000", 90),
      mockKey("dev", "PORT", "3000", 120),
      mockKey("staging", "DATABASE_URL", "postgres://demo:invented@staging:5432/shop", 12),
      mockKey("staging", "STRIPE_SECRET_KEY", "sk_test_invented51Hx9Qa7", 34),
      mockKey("staging", "RESEND_API_KEY", "re_invented_4kd8s02k", 34),
      mockKey("staging", "SESSION_SECRET", "invented-staging-secret-111", 90),
      mockKey("prod", "DATABASE_URL", "postgres://demo:invented@prod:5432/shop", 200),
      mockKey("prod", "STRIPE_SECRET_KEY", "sk_live_invented9Zk2Lm4", 200, "Rotate each January"),
      mockKey("prod", "SESSION_SECRET", "invented-prod-secret-2222", 410),
    ],
    runs: [
      run(4, "dev", ["/home/demo/.bun/bin/bun", "run", "dev"], ["DATABASE_URL", "PORT"]),
      run(58, "dev", ["/home/demo/.bun/bin/bun", "test"], ["DATABASE_URL"]),
      run(60 * 26, "staging", ["/usr/bin/docker", "compose", "up"], ["DATABASE_URL"]),
    ],
  };
  const weather: MockProject = {
    id: "weather-bot",
    name: "Weather Bot",
    origin: "github.com/demo/weather-bot",
    stages: stages("dev", "prod"),
    created_at: now - 40 * DAY,
    keys: [
      mockKey("dev", "SLACK_BOT_TOKEN", "xoxb-invented-77281920", 8),
      mockKey("dev", "FORECAST_API_KEY", "invented-forecast-key-91", 8),
      mockKey("prod", "SLACK_BOT_TOKEN", "xoxb-invented-99817263", 8),
      mockKey("prod", "FORECAST_API_KEY", "invented-forecast-key-91", 8),
    ],
    runs: [],
  };

  const items: MockItem[] = [
    login("GitHub", "demo-sparrow", "Quiet-Marble-Orbit-42", "https://github.com/login", {
      totp: true,
      favorite: true,
      tags: ["work"],
      days: 3,
    }),
    login("Proton Mail", "demo@example.com", "velvet9.Harbor!kite", "https://mail.proton.me", {
      totp: true,
      favorite: true,
      days: 60,
    }),
    login("Northwind Bank", "demo.person", "sunflower1", "https://bank.example.com", {
      tags: ["finance"],
      days: 700,
    }),
    login(
      "Hetzner Cloud",
      "ops@example.com",
      "copper-Lagoon-88-tin",
      "https://console.hetzner.com",
      {
        totp: true,
        tags: ["work", "servers"],
      },
    ),
    login("Figma", "demo@example.com", "paper-boat-2024", "https://www.figma.com", {
      tags: ["work"],
    }),
    login("Old Forum", "sparrow_fan", "paper-boat-2024", "https://forum.example.org", {
      days: 1200,
    }),
    login("Grocery Store", "demo@example.com", "paper-boat-2024", "https://groceries.example.com", {
      tags: ["home"],
    }),
    login("Train Tickets", "demo@example.com", "Winter-Rails-771!", "https://trains.example.com", {
      tags: ["travel"],
    }),
    login("Streaming", "family@example.com", "movie-night-lamp-5", "https://tv.example.com", {
      tags: ["home"],
    }),
    {
      id: newId(),
      kind: "note",
      title: "Home Wi-Fi",
      fields: [field("notes", "Note", "note", "Network: Nest-5G\nPassword: invented-wifi-pass")],
      tags: ["home"],
      favorite: false,
      history: [],
      created_at: now - 500 * DAY,
      updated_at: now - 80 * DAY,
    },
    {
      id: newId(),
      kind: "card",
      title: "Everyday Card",
      fields: [
        field("holder", "Name on card", "text", "Demo Person"),
        field("number", "Card number", "number", "4000 0000 0000 0002"),
        field("expiry", "Expires", "date", "2029-04"),
        field("code", "Security code", "number", "123"),
        field("notes", "Notes", "note", ""),
      ],
      tags: ["finance"],
      favorite: true,
      history: [],
      created_at: now - 300 * DAY,
      updated_at: now - 90 * DAY,
    },
    {
      id: newId(),
      kind: "identity",
      title: "Demo Person",
      fields: [
        field("name", "Full name", "text", "Demo Person"),
        field("email", "Email", "email", "demo@example.com"),
        field("phone", "Phone", "phone", "+1 555 0100"),
        field("address", "Address", "text", "1 Example Street, Springfield"),
        field("notes", "Notes", "note", ""),
      ],
      tags: [],
      favorite: false,
      history: [],
      created_at: now - 400 * DAY,
      updated_at: now - 400 * DAY,
    },
  ];

  return {
    projects: [shop, weather],
    items,
    approvals: approvals(),
    rules: [
      {
        id: newId(),
        project: "lantern-shop",
        project_name: "Lantern Shop",
        stage: "dev",
        command: { starts_with: ["/home/demo/.bun/bin/bun", "test"] },
        root: "/home/demo/code/lantern-shop/.git",
        keys: ["DATABASE_URL", "SESSION_SECRET"],
        unmasked: false,
        created_at: now - 9 * DAY,
        expires_at: null,
        last_used_at: now - 58 * MINUTE,
      },
      {
        id: newId(),
        project: "weather-bot",
        project_name: "Weather Bot",
        stage: "dev",
        command: { exactly: ["/usr/bin/env", "node", "bot.js"] },
        root: "/home/demo/code/weather-bot/.git",
        keys: ["SLACK_BOT_TOKEN"],
        unmasked: true,
        created_at: now - 2 * HOUR,
        expires_at: now + 6 * HOUR,
        last_used_at: null,
      },
    ],
    activity: [
      activity(4, "run_allowed", {
        project: "lantern-shop",
        stage: "dev",
        command: ["/home/demo/.bun/bin/bun", "run", "dev"],
        folder: "/home/demo/code/lantern-shop",
        keys: ["DATABASE_URL", "PORT"],
        program: "/usr/bin/claude",
      }),
      activity(31, "run_denied", {
        project: "lantern-shop",
        stage: "prod",
        command: ["/usr/bin/printenv"],
        folder: "/home/demo/code/lantern-shop",
        program: "/usr/bin/claude",
        detail: "Denied by you",
      }),
      activity(42, "revealed", { detail: "GitHub: Password" }),
      activity(75, "key_rotated", {
        project: "weather-bot",
        stage: "dev",
        keys: ["SLACK_BOT_TOKEN"],
      }),
      activity(76, "unlocked", { detail: "PIN" }),
      activity(60 * 9, "locked", { detail: "Screen locked" }),
      activity(60 * 25, "backed_up", { detail: "/home/demo/Backups" }),
      activity(60 * 26, "rule_added", {
        project: "lantern-shop",
        stage: "dev",
        command: ["/home/demo/.bun/bin/bun", "test"],
      }),
      activity(60 * 27, "unlock_failed", { detail: "Wrong master password" }),
      activity(60 * 28, "imported", {
        project: "lantern-shop",
        stage: "dev",
        keys: ["DATABASE_URL", "STRIPE_SECRET_KEY", "RESEND_API_KEY"],
      }),
    ],
    copies: [1, 2, 3, 4, 5].map((number) => ({
      number,
      written_at: now - number * 7 * HOUR,
    })),
    settings: { ...DEFAULT_SETTINGS },
    lastBackupAt: now - 25 * HOUR,
    hasPin: true,
    hasSecurityKey: false,
  };
}

/** Very long names and thousands of rows, to find clipping and slow lists. */
export function longVault(): MockVault {
  const vault = normalVault();
  const long = "a-really-long-name-that-somebody-typed-without-thinking-about-the-width";
  vault.projects.unshift({
    ...structuredClone(vault.projects[0]!),
    id: long.slice(0, 64),
    name: "The project whose name is far too long to fit in any sidebar or heading at all",
    origin: `git.${long}.example.com/${long}/${long}`,
    stages: ["dev", "test", "preview", "staging", "canary", "performance-testing", "prod"].map(
      (name) => ({ name, protected: name === "prod" }),
    ),
    keys: Array.from({ length: 160 }, (_, index) =>
      mockKey(
        index % 3 === 0 ? "dev" : index % 3 === 1 ? "staging" : "prod",
        `NEXT_PUBLIC_${"VERY_LONG_".repeat(index % 7)}KEY_NAME_${index}`,
        `invented-long-value-${index}-${"x".repeat(index * 9)}`,
        index,
        index % 5 === 0 ? `A note that keeps going. ${"It never seems to end. ".repeat(8)}` : "",
      ),
    ),
  });
  for (let index = 0; index < 30; index += 1) {
    vault.projects.push({
      ...structuredClone(vault.projects[2]!),
      id: `service-${index}`,
      name: `Service ${index}`,
    });
  }

  const sample = vault.items[0]!;
  for (let index = 0; index < 5_000; index += 1) {
    vault.items.push({
      ...structuredClone(sample),
      id: newId(),
      title:
        index % 50 === 0
          ? `Account ${index} ${"with a long title ".repeat(9)}`
          : `Account ${index}`,
      favorite: false,
      tags: index % 9 === 0 ? ["archive", `team-${index % 40}`] : [],
    });
  }

  const request = vault.approvals[0]!;
  if ("run" in request.kind) {
    request.kind.run.command.push(
      ...Array.from({ length: 60 }, (_, index) => `--option-${index}=${long}`),
    );
    request.kind.run.keys = Array.from(
      { length: 48 },
      (_, index) => `NEXT_PUBLIC_KEY_NUMBER_${index}`,
    );
    request.folder = `/home/demo/${`${long}/`.repeat(4)}`;
  }

  return vault;
}
