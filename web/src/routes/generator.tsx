import { createFileRoute } from "@tanstack/react-router";
import { GeneratorScreen } from "../components/generator/generator-screen";

export const Route = createFileRoute("/generator")({
  component: GeneratorScreen,
  staticData: { section: "generator" },
});
