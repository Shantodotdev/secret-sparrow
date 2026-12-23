import { useQueryClient } from "@tanstack/react-query";
import { api, type Settings } from "../../lib/api";
import { reportError } from "../../lib/errors";
import { settingsQuery } from "../../lib/queries";
import { changedSettings } from "./options";

/** Saves a setting at once: shown right away, and put back if the agent refuses it. */
export function useSaveSettings() {
  const queries = useQueryClient();

  return (change: Partial<Settings>) => {
    const key = settingsQuery.queryKey;
    const before = queries.getQueryData(key);
    if (!before) return;

    const settings = changedSettings(before, change);
    queries.setQueryData(key, settings);
    api.call("update_settings", { settings }).catch((error: unknown) => {
      queries.setQueryData(key, before);
      void queries.invalidateQueries({ queryKey: key });
      reportError(error);
    });
  };
}
