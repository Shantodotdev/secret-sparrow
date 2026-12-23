import { useState, type ReactNode } from "react";
import { ApiError } from "../../lib/api";
import { moveBetweenRows } from "../../lib/focus";
import { toast } from "../../lib/toast";
import { Badge, type Tone } from "../badge";
import { Button, type ButtonVariant } from "../button";
import { Checkbox } from "../checkbox";
import { ConfirmDialog } from "../confirm-dialog";
import { CopyButton } from "../copy-button";
import { EmptyState } from "../empty-state";
import { ErrorState } from "../error-state";
import { Field } from "../field";
import { Fingerprint } from "../fingerprint";
import { Input, PasswordInput } from "../input";
import { Kbd } from "../kbd";
import { ListGroupHeader, ListRow } from "../list-row";
import { Icon } from "../icon";
import { Logo } from "../logo";
import { Masked } from "../masked";
import { ContextMenu, Menu, type MenuItem } from "../menu";
import { Drawer, Modal } from "../modal";
import { Page } from "../page";
import { PageHeader } from "../page-header";
import { Panel } from "../panel";
import { RelativeTime } from "../relative-time";
import { RevealValue } from "../reveal-value";
import { SearchInput } from "../search-input";
import { Segmented } from "../segmented";
import { FilterSelect, Select } from "../select";
import { SkeletonFields, SkeletonPanel } from "../skeleton";
import { StatCard } from "../stat-card";
import { Progress, StrengthMeter } from "../strength-meter";
import { Switch } from "../switch";
import { Tabs } from "../tabs";
import { Textarea } from "../textarea";
import { Tooltip } from "../tooltip";

const VARIANTS: ButtonVariant[] = ["primary", "secondary", "ghost", "danger"];
const TONE_NAMES: Tone[] = ["neutral", "blue", "green", "yellow", "red", "purple", "cyan"];
const MENU: MenuItem[] = [
  { label: "Edit", icon: "edit", onSelect: () => {} },
  { label: "Duplicate", icon: "copy", onSelect: () => {}, shortcut: "Ctrl D" },
  "separator",
  { label: "Delete", icon: "trash", danger: true, onSelect: () => {} },
];
const STATUS = [
  { value: "all", label: "All" },
  { value: "weak", label: "Weak", icon: "warning" as const, iconClassName: "text-yellow" },
  { value: "reused", label: "Reused", icon: "refresh" as const },
  { value: "old", label: "Older than a year", icon: "clock" as const },
];

const pause = () => new Promise((resolve) => setTimeout(resolve, 600));
const copied = async () => ({ clears_at: Date.now() + 30_000 });

function Row({ children }: { children: ReactNode }) {
  return <div className="flex flex-wrap items-center gap-3">{children}</div>;
}

/** Every component in every state, for checking the design. Mock builds only. */
export function Gallery() {
  const [busy, setBusy] = useState(false);
  const [checked, setChecked] = useState(true);
  const [view, setView] = useState<"list" | "board">("list");
  const [choice, setChoice] = useState("all");
  const [query, setQuery] = useState("");
  const [open, setOpen] = useState<"modal" | "drawer" | "confirm" | null>(null);
  const [collapsed, setCollapsed] = useState(false);
  const close = () => setOpen(null);

  return (
    <Page>
      <PageHeader
        title="Gallery"
        badge={<Badge tone="green">Mock</Badge>}
        actions={
          <>
            <Menu label="Page actions" items={MENU} />
            <Button variant="primary" icon="plus">
              New item
            </Button>
          </>
        }
      />

      <div className="flex flex-wrap items-center gap-3">
        <SearchInput label="Search items" value={query} onChange={setQuery} />
        <FilterSelect label="Status" value={choice} options={STATUS} onChange={setChoice} />
        <FilterSelect label="Tag" value="all" options={STATUS.slice(0, 1)} onChange={() => {}} />
        <div className="ml-auto">
          <Segmented
            label="View"
            value={view}
            onChange={setView}
            options={[
              { value: "list", label: "List", icon: "list" },
              { value: "board", label: "Board", icon: "grid" },
            ]}
          />
        </div>
      </div>

      <div className="grid grid-cols-[repeat(auto-fit,minmax(180px,1fr))] gap-3.5">
        <StatCard label="Items" value={214} to="/items" />
        <StatCard label="Weak passwords" value={3} tone="yellow" />
        <StatCard label="Reused passwords" value={2} tone="red" />
        <StatCard label="Last backup" value={undefined} />
      </div>

      <div className="grid grid-cols-2 gap-3.5 max-split:grid-cols-1 wide:grid-cols-3">
        <Panel title="Buttons">
          <div className="grid gap-3">
            {(["md", "sm"] as const).map((size) => (
              <Row key={size}>
                {VARIANTS.map((variant) => (
                  <Button key={variant} variant={variant} size={size}>
                    {variant[0]!.toUpperCase() + variant.slice(1)}
                  </Button>
                ))}
              </Row>
            ))}
            <Row>
              <Button
                variant="primary"
                busy={busy}
                onClick={() => {
                  setBusy(true);
                  void pause().then(() => setBusy(false));
                }}
              >
                Click to busy
              </Button>
              <Button busy>Saving</Button>
              <Button disabled>Disabled</Button>
              <Button icon="download">Export</Button>
              <Button iconOnly icon="edit" label="Edit" />
              <Button iconOnly size="sm" variant="ghost" icon="trash" label="Delete" />
            </Row>
          </div>
        </Panel>

        <Panel title="Fields">
          <Field label="Title">
            <Input defaultValue="Northwind Bank" />
          </Field>
          <Field label="Password" error="The password is too short.">
            <PasswordInput defaultValue="invented" />
          </Field>
          <Field label="Kind">
            <Select label="Kind" value={choice} options={STATUS} onChange={setChoice} />
          </Field>
          <Field label="Notes">
            <Textarea rows={2} placeholder="Anything worth remembering" />
          </Field>
        </Panel>

        <Panel title="Choices">
          <div className="grid gap-4">
            <Row>
              <Checkbox checked={checked} onChange={setChecked}>
                Lock on sleep
              </Checkbox>
              <Checkbox checked={false} onChange={() => {}}>
                Off
              </Checkbox>
              <Checkbox checked disabled onChange={() => {}}>
                Disabled
              </Checkbox>
              <Switch label="Start at login" checked={checked} onChange={setChecked} />
              <Switch label="Off" checked={false} onChange={() => {}} />
            </Row>
            <Row>
              {TONE_NAMES.map((tone) => (
                <Badge key={tone} tone={tone}>
                  {tone}
                </Badge>
              ))}
            </Row>
            <Row>
              <Kbd>Ctrl</Kbd>
              <Kbd>K</Kbd>
              <Tooltip text="A short label">
                <Button size="sm" icon="info">
                  Hover me
                </Button>
              </Tooltip>
              <Logo size={32} />
              <Logo size={16} />
            </Row>
            <StrengthMeter score={1} />
            <StrengthMeter score={2} />
            <StrengthMeter score={4} />
            <StrengthMeter score={null} />
            <Progress label="Passwords checked" value={7} max={10} />
          </div>
        </Panel>

        <Panel title="Overlays">
          <Row>
            <Button onClick={() => setOpen("modal")}>Dialog</Button>
            <Button onClick={() => setOpen("drawer")}>Drawer</Button>
            <Button onClick={() => setOpen("confirm")}>Confirm</Button>
            <Menu label="Actions" items={MENU} trigger={{ text: "Menu", variant: "secondary" }} />
            <Button onClick={() => toast.error("The vault file could not be written.")}>
              Error
            </Button>
            <Button onClick={() => toast.copied(Date.now() + 30_000)}>Copied</Button>
          </Row>
          <ContextMenu label="Row actions" items={MENU} className="mt-3">
            <button
              type="button"
              className="h-20 w-full rounded-md border border-dashed border-line-strong text-muted"
            >
              Right click here
            </button>
          </ContextMenu>
          <div className="mt-3">
            <Tabs
              label="Sample tabs"
              tabs={[
                { label: "Gallery", to: "/gallery", exact: true },
                { label: "Settings", to: "/settings", count: 3 },
              ]}
            />
          </div>
        </Panel>

        <Panel title="Secrets">
          <div className="grid gap-3">
            <Masked />
            <Masked length={24} />
            <RevealValue
              label="password"
              reveal={() => pause().then(() => "invented-Quiet-Marble-42")}
            />
            <Row>
              <CopyButton label="Copy password" copy={copied} />
              <CopyButton
                label="Copy that fails"
                copy={() =>
                  Promise.reject(
                    new ApiError({ code: "device", message: "The clipboard is not available." }),
                  )
                }
              />
              <Fingerprint value="9f2c41ab" />
              <Fingerprint value={null} />
              <span className="text-sm text-muted">
                <RelativeTime at={Date.now() - 300_000} />
              </span>
            </Row>
          </div>
        </Panel>

        <Panel title="Rows" flush>
          <div className="px-1.5" onKeyDown={moveBetweenRows}>
            <ListGroupHeader
              label="Logins"
              count={3}
              collapsed={collapsed}
              onToggle={() => setCollapsed(!collapsed)}
              icon={<Icon name="key-round" className="text-green" />}
            />
            {!collapsed &&
              [
                "GitHub",
                "Northwind Bank",
                "An account with a very long title that cannot fit on one line at all",
              ].map((title, index) => (
                <ListRow
                  key={title}
                  label={title}
                  selected={index === 1}
                  onClick={() => {}}
                  leading={<Icon name="key-round" className="text-muted" />}
                  title={title}
                  detail="demo@example.com"
                  meta={<span>3 d ago</span>}
                  actions={<CopyButton label={`Copy password of ${title}`} copy={copied} />}
                />
              ))}
          </div>
        </Panel>

        <Panel title="Nothing yet">
          <EmptyState
            icon="star"
            title="No favorites"
            action={<Button size="sm">Browse items</Button>}
          />
        </Panel>
        <Panel title="Failed">
          <ErrorState
            error={new ApiError({ code: "io", message: "The background agent is not running." })}
            onRetry={() => {}}
          />
        </Panel>
        <SkeletonPanel rows={4} />
        <Panel title="Loading a form">
          <SkeletonFields fields={3} />
        </Panel>
      </div>

      <Modal
        open={open === "modal"}
        onClose={close}
        title="New login"
        footer={
          <>
            <Button onClick={close}>Cancel</Button>
            <Button variant="primary" onClick={close}>
              Save
            </Button>
          </>
        }
      >
        <Field label="Title">
          <Input />
        </Field>
        <Field label="Password">
          <PasswordInput />
        </Field>
        <Field label="Kind">
          <Select label="Kind" value={choice} options={STATUS} onChange={setChoice} />
        </Field>
      </Modal>
      <Drawer open={open === "drawer"} onClose={close} title="GitHub">
        <SkeletonFields />
      </Drawer>
      <ConfirmDialog
        open={open === "confirm"}
        onClose={close}
        title="Delete Lantern Shop?"
        danger
        confirmLabel="Delete project"
        typeToConfirm="lantern-shop"
        onConfirm={pause}
      >
        Its 12 keys are deleted from every stage.
      </ConfirmDialog>
    </Page>
  );
}
