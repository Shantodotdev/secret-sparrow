import { Link, type LinkProps } from "@tanstack/react-router";
import type { Ref } from "react";
import { Badge } from "./badge";

export type Tab = {
  label: string;
  to: LinkProps["to"];
  params?: Record<string, string>;
  count?: number;
  /** Active only on this exact path, not on the paths below it. */
  exact?: boolean;
};

/** Tabs that are routes: each one has its own address. */
export function Tabs({
  label,
  tabs,
  ref,
}: {
  label: string;
  tabs: Tab[];
  /** The part that scrolls when the tabs do not fit. */
  ref?: Ref<HTMLElement>;
}) {
  return (
    <nav
      ref={ref}
      aria-label={label}
      className="flex min-w-0 gap-5 overflow-x-auto border-b border-line"
    >
      {tabs.map((tab) => (
        <Link
          key={`${tab.to} ${tab.label}`}
          to={tab.to}
          params={tab.params as LinkProps["params"]}
          activeOptions={{ exact: tab.exact ?? false, includeSearch: false }}
          className="relative flex h-10 shrink-0 items-center gap-2 rounded-sm font-medium whitespace-nowrap text-muted -outline-offset-2! hover:text-ink data-[status=active]:text-ink data-[status=active]:after:absolute data-[status=active]:after:inset-x-0 data-[status=active]:after:bottom-0 data-[status=active]:after:h-0.5 data-[status=active]:after:bg-focus"
        >
          {tab.label}
          {tab.count !== undefined && <Badge>{tab.count}</Badge>}
        </Link>
      ))}
    </nav>
  );
}
