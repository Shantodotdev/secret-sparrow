import type { LinkProps } from "@tanstack/react-router";
import type { IconName } from "../components/icon";

/** The sidebar entry a route belongs to. Every route names it in its `staticData`. */
export type Section =
  | "home"
  | "items"
  | "favorites"
  | "generator"
  | "report"
  | "project"
  | "approvals"
  | "activity"
  | "settings";

declare module "@tanstack/react-router" {
  interface StaticDataRouteOption {
    section?: Section;
  }
}

export type Destination = {
  section: Section;
  label: string;
  to: NonNullable<LinkProps["to"]>;
  icon: IconName;
  color: string;
  /** The shortcut that goes there. */
  keys: string;
};

export const VAULT_PAGES: Destination[] = [
  { section: "home", label: "Home", to: "/", icon: "home", color: "text-blue", keys: "g h" },
  {
    section: "items",
    label: "All items",
    to: "/items",
    icon: "key-round",
    color: "text-green",
    keys: "g i",
  },
  {
    section: "favorites",
    label: "Favorites",
    to: "/favorites",
    icon: "star",
    color: "text-yellow",
    keys: "g f",
  },
  {
    section: "generator",
    label: "Generator",
    to: "/generator",
    icon: "wand",
    color: "text-purple",
    keys: "g p",
  },
  {
    section: "report",
    label: "Security report",
    to: "/report",
    icon: "shield-check",
    color: "text-cyan",
    keys: "g r",
  },
];

export const SYSTEM_PAGES: Destination[] = [
  {
    section: "approvals",
    label: "Approvals",
    to: "/approvals",
    icon: "check-circle",
    color: "text-yellow",
    keys: "g a",
  },
  {
    section: "activity",
    label: "Activity",
    to: "/activity",
    icon: "activity",
    color: "text-cyan",
    keys: "g v",
  },
  {
    section: "settings",
    label: "Settings",
    to: "/settings",
    icon: "settings",
    color: "text-purple",
    keys: "g s",
  },
];

/** The color of a stage's icon: protected stages stand out. */
export function stageColor(stage: { name: string; protected: boolean }): string {
  if (stage.protected) return "text-red";
  if (stage.name === "dev") return "text-green";

  return stage.name === "staging" ? "text-yellow" : "text-cyan";
}
