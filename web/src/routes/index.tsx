import { createFileRoute } from "@tanstack/react-router";
import { HomeScreen } from "../components/home/home-screen";

export const Route = createFileRoute("/")({
  component: HomeScreen,
  staticData: { section: "home" },
});
