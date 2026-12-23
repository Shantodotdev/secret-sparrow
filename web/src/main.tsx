import { QueryClientProvider } from "@tanstack/react-query";
import { createRouter, RouterProvider } from "@tanstack/react-router";
import { createRoot } from "react-dom/client";
import { EmptyState } from "./components/empty-state";
import { AgentStateProvider } from "./lib/agent-state";
import { createQueryClient } from "./lib/queries";
import { routeTree } from "./routeTree.gen";
import "./styles.css";

const router = createRouter({
  routeTree,
  defaultNotFoundComponent: () => <EmptyState icon="search" title="Page not found" />,
});

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}

const queries = createQueryClient();
const root = document.getElementById("root");
if (!root) throw new Error("The page has no #root element");

createRoot(root).render(
  <QueryClientProvider client={queries}>
    <AgentStateProvider>
      <RouterProvider router={router} />
    </AgentStateProvider>
  </QueryClientProvider>,
);
