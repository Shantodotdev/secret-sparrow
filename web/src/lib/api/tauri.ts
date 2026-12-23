import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ApiError, type AgentState, type Api, type ProtoError } from "./types";

function isProtoError(error: unknown): error is ProtoError {
  return typeof error === "object" && error !== null && "code" in error && "message" in error;
}

/** Talks to the app's own process, which talks to the agent. */
export const tauriApi: Api = {
  async call(name, args) {
    try {
      return await invoke(name, { args });
    } catch (error) {
      // Anything else is a fault in the app itself, and its text is not meant for the user.
      throw new ApiError(
        isProtoError(error)
          ? error
          : { code: "internal", message: "Something went wrong in the app." },
      );
    }
  },

  watch(onChange) {
    let stopped = false;
    const update = (state: AgentState) => {
      if (!stopped) onChange(state);
    };

    // Listen first, so no change falls between the current state and the first event.
    const listening = listen<AgentState>("agent-state", (event) => update(event.payload));
    void listening
      .then(() => invoke<AgentState>("agent_state"))
      .then(update, () => update({ agent: "stopped" }));

    return () => {
      stopped = true;
      void listening.then((stop) => stop());
    };
  },
};
