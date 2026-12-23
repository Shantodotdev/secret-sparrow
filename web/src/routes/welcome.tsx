import { createFileRoute } from "@tanstack/react-router";
import { Onboarding } from "../components/gates/onboarding";

export const Route = createFileRoute("/welcome")({ component: Onboarding });
