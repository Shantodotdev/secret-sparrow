import { tauriApi } from "./tauri";
import type { Api } from "./types";

export * from "./types";

/**
 * The app's commands. Only a build in mock mode has the mock in it, so a release can never show
 * invented data or run without the agent.
 */
export const api: Api =
  import.meta.env.MODE === "mock" ? (await import("./mock")).mockApi : tauriApi;
