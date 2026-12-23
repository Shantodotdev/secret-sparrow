import { createFileRoute, Outlet, useNavigate, useParams } from "@tanstack/react-router";
import { Page } from "../components/page";
import { PageHeader } from "../components/page-header";
import { PersonalGate } from "../components/personal-gate";
import { SkeletonRows } from "../components/skeleton";
import { SplitView } from "../components/split-view";

export const Route = createFileRoute("/items")({
  component: Items,
  staticData: { section: "items" },
  validateSearch: (search: Record<string, unknown>): { new?: "login" } =>
    search.new === "login" ? { new: "login" } : {},
});

function Items() {
  const { itemId } = useParams({ strict: false });
  const navigate = useNavigate();

  return (
    <PersonalGate>
      <Page fill>
        <PageHeader title="All items" />
        <SplitView
          label="Item"
          open={itemId !== undefined}
          onClose={() => void navigate({ to: "/items" })}
          list={
            <div className="p-1.5">
              <SkeletonRows rows={8} />
            </div>
          }
          detail={<Outlet />}
        />
      </Page>
    </PersonalGate>
  );
}
