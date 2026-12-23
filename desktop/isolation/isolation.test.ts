import { beforeAll, expect, test } from "bun:test";

type Message = {
  cmd: string;
  callback: number;
  error: number;
  payload: unknown;
  options?: unknown;
};

let hook: (message: Message) => Message;

beforeAll(async () => {
  const window: { __TAURI_ISOLATION_HOOK__?: typeof hook } = {};
  new Function("window", await Bun.file(`${import.meta.dir}/isolation.js`).text())(window);
  hook = window.__TAURI_ISOLATION_HOOK__!;
});

const send = (cmd: string, payload: unknown) =>
  hook({ cmd, payload, callback: 1, error: 2, options: { headers: { invented: "yes" } } });

test("a command of the app passes without its headers", () => {
  const payload = { args: { id: "invented" } };
  expect(send("reveal_key", payload)).toEqual({
    cmd: "reveal_key",
    callback: 1,
    error: 2,
    payload,
  });
  expect(send("agent_state", {}).cmd).toBe("agent_state");
});

test.each([
  ["a call the page may not make", "run_env", { args: {} }],
  ["a plugin", "plugin:dialog|open", { options: {} }],
  ["another event", "plugin:event|listen", { event: "tauri://drag-drop" }],
  ["an extra key", "status", { args: {}, extra: 1 }],
  ["arguments that are a list", "status", { args: [] }],
  ["a body of bytes", "status", new Uint8Array(4)],
  ["too much", "save_key", { args: { note: "x".repeat(2 * 1024 * 1024) } }],
])("%s is emptied", (_, cmd, payload) => {
  expect(send(cmd, payload)).toEqual({ cmd: "refused", callback: 1, error: 2, payload: {} });
});
