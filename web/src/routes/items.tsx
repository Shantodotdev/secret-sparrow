import { createFileRoute, Outlet } from "@tanstack/react-router";
import type { ItemKind } from "../lib/api";
import { isKind } from "../components/items/kinds";
import { ItemsScreen } from "../components/items/items-screen";

export const Route = createFileRoute("/items")({
  component: () => (
    <>
      <ItemsScreen base="/items" />
      <Outlet />
    </>
  ),
  staticData: { section: "items" },
  validateSearch: (search: Record<string, unknown>): { new?: ItemKind } =>
    isKind(search.new) ? { new: search.new } : {},
});
