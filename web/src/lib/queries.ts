import { infiniteQueryOptions, QueryClient, queryOptions } from "@tanstack/react-query";
import { api, type ActivityEntry, type Commands } from "./api";

/**
 * Nothing goes stale by time: the agent's revision says when to read again. Unused answers are
 * dropped soon. Secrets are never cached: reveal, copy, one-time codes, generated passwords and
 * import previews are plain calls.
 */
export function createQueryClient() {
  return new QueryClient({
    defaultOptions: {
      queries: {
        staleTime: Infinity,
        gcTime: 30_000,
        retry: false,
        refetchOnWindowFocus: false,
        refetchOnReconnect: false,
        // The agent is local; being offline changes nothing.
        networkMode: "always",
      },
    },
  });
}

type NoArgs = {
  [Name in keyof Commands]: Record<string, never> extends Commands[Name]["args"] ? Name : never;
}[keyof Commands];

function read<Name extends NoArgs>(name: Name) {
  return queryOptions({
    queryKey: [name] as const,
    queryFn: () => api.call(name, {} as Commands[Name]["args"]),
  });
}

/** Keys under this prefix name personal items. They are dropped when personal items lock. */
export const PERSONAL = "personal";

export const overviewQuery = read("overview");
export const projectsQuery = read("projects");
export const approvalsQuery = read("approvals");
export const rulesQuery = read("rules");
export const settingsQuery = read("settings");
export const copiesQuery = read("copies");
export const appInfoQuery = read("app_info");
export const hookStatusQuery = read("hook_status");
export const autostartQuery = read("autostart");

export const projectQuery = (id: string) =>
  queryOptions({ queryKey: ["project", id], queryFn: () => api.call("project", { id }) });

export const itemsQuery = queryOptions({
  queryKey: [PERSONAL, "items"],
  queryFn: () => api.call("items", {}),
});

export const itemQuery = (id: string) =>
  queryOptions({ queryKey: [PERSONAL, "item", id], queryFn: () => api.call("item", { id }) });

export const reportQuery = queryOptions({
  queryKey: [PERSONAL, "report"],
  queryFn: () => api.call("report", {}),
});

/** Activity, newest first, loaded in pages of `limit`. */
export const activityQuery = (limit = 100) =>
  infiniteQueryOptions({
    queryKey: ["activity", limit],
    queryFn: ({ pageParam }) => api.call("activity", { before: pageParam, limit }),
    initialPageParam: null as number | null,
    getNextPageParam: (page: ActivityEntry[]) =>
      page.length < limit ? undefined : (page.at(-1)?.at ?? undefined),
  });
