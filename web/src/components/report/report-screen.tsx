import { useQuery } from "@tanstack/react-query";
import { useState, type ReactNode } from "react";
import type { ReportItem } from "../../lib/api";
import { count } from "../../lib/format";
import { moveBetweenRows } from "../../lib/focus";
import { reportQuery } from "../../lib/queries";
import { visibleText } from "../../lib/untrusted";
import { Badge } from "../badge";
import { Button } from "../button";
import { EmptyState } from "../empty-state";
import { ErrorState } from "../error-state";
import { Icon } from "../icon";
import { ItemTile } from "../items/item-tile";
import { ListRow } from "../list-row";
import { Page } from "../page";
import { PageHeader } from "../page-header";
import { Panel } from "../panel";
import { PersonalGate } from "../personal-gate";
import { SkeletonCards, SkeletonPanel } from "../skeleton";
import { StatCard } from "../stat-card";

const PAGE = 50;

export function ReportScreen() {
  return (
    <PersonalGate>
      <Page>
        <PageHeader title="Security report" />
        <Content />
      </Page>
    </PersonalGate>
  );
}

function Content() {
  const report = useQuery(reportQuery);

  if (!report.data) {
    if (report.error) {
      return (
        <PersonalGate error={report.error}>
          <ErrorState error={report.error} onRetry={() => void report.refetch()} />
        </PersonalGate>
      );
    }
    return (
      <>
        <SkeletonCards count={3} />
        <div className="grid items-start gap-3.5 xl:grid-cols-2">
          <SkeletonPanel />
          <SkeletonPanel />
        </div>
      </>
    );
  }

  const { checked, weak, reused } = report.data;
  const shared = reused.reduce((total, group) => total + group.length, 0);

  return (
    <>
      <div className="grid grid-cols-[repeat(auto-fit,minmax(180px,1fr))] gap-3.5">
        <StatCard label="Passwords checked" value={checked} />
        <StatCard label="Weak" value={weak.length} tone={weak.length > 0 ? "yellow" : undefined} />
        <StatCard label="Reused" value={shared} tone={shared > 0 ? "yellow" : undefined} />
      </div>

      {weak.length === 0 && reused.length === 0 ? (
        <div className="panel">
          <EmptyState
            icon="shield-check"
            title={checked === 0 ? "No passwords to check yet" : "Nothing to fix"}
            className="min-h-60"
          />
        </div>
      ) : (
        <div className="grid items-start gap-3.5 xl:grid-cols-2">
          <Panel title="Weak passwords" flush>
            <div className="px-2" onKeyDown={moveBetweenRows}>
              {weak.length === 0 ? (
                <Clear />
              ) : (
                <Paged total={weak.length}>
                  {(limit) =>
                    weak
                      .slice(0, limit)
                      .map(({ item, strength }) => (
                        <Account
                          key={item.id}
                          item={item}
                          meta={
                            <Badge tone={strength.score < 2 ? "red" : "yellow"}>
                              {strength.score < 1
                                ? "Very weak"
                                : strength.score < 2
                                  ? "Weak"
                                  : "Fair"}
                            </Badge>
                          }
                        />
                      ))
                  }
                </Paged>
              )}
            </div>
          </Panel>

          <Panel title="Reused passwords" flush>
            <div className="px-2" onKeyDown={moveBetweenRows}>
              {reused.length === 0 ? (
                <Clear />
              ) : (
                <Paged total={reused.length}>
                  {(limit) =>
                    reused.slice(0, limit).map((group, index) => (
                      <section
                        key={group[0]?.id ?? index}
                        className="mb-2 overflow-hidden rounded-lg border border-line bg-raised last:mb-0"
                      >
                        <h3 className="flex items-center gap-2 px-3 pt-2.5 pb-1 text-xs font-medium text-muted">
                          <Icon name="copy" size={14} />
                          Same password in {count(group.length, "account")}
                        </h3>
                        <Paged total={group.length}>
                          {(shownAccounts) =>
                            group
                              .slice(0, shownAccounts)
                              .map((item) => <Account key={item.id} item={item} />)
                          }
                        </Paged>
                      </section>
                    ))
                  }
                </Paged>
              )}
            </div>
          </Panel>
        </div>
      )}
    </>
  );
}

function Clear() {
  return <EmptyState icon="check-circle" title="Nothing to fix" />;
}

/** Shows the first entries, and more on request. */
function Paged({ total, children }: { total: number; children: (limit: number) => ReactNode }) {
  const [limit, setLimit] = useState(PAGE);

  return (
    <>
      {children(limit)}
      {total > limit && (
        <div className="flex justify-center py-2">
          <Button size="sm" onClick={() => setLimit(limit + PAGE)}>
            Show more
          </Button>
        </div>
      )}
    </>
  );
}

function Account({ item, meta }: { item: ReportItem; meta?: ReactNode }) {
  const title = visibleText(item.title);
  const subtitle = visibleText(item.subtitle);

  return (
    <ListRow
      label={[title, subtitle].filter(Boolean).join(", ")}
      link={{ to: "/items/$itemId", params: { itemId: item.id } }}
      leading={<ItemTile kind="login" title={item.title} />}
      title={
        <>
          <span className="block truncate leading-4.5 font-medium">{title}</span>
          <span className="block h-4 truncate text-xs text-muted">{subtitle}</span>
        </>
      }
      meta={
        <>
          {meta}
          <Icon name="chevron-right" />
        </>
      }
    />
  );
}
