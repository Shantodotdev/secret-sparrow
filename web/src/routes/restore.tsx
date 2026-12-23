import { createFileRoute } from "@tanstack/react-router";
import { Restore } from "../components/gates/restore";

export const Route = createFileRoute("/restore")({ component: Restore });
