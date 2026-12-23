import { createFileRoute, Outlet } from "@tanstack/react-router";
import { ItemsScreen } from "../components/items/items-screen";

export const Route = createFileRoute("/favorites")({
  component: () => (
    <>
      <ItemsScreen base="/favorites" />
      <Outlet />
    </>
  ),
  staticData: { section: "favorites" },
});
