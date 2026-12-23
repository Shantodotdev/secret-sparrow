import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import type { Overview, Settings } from "../../lib/api";
import { overviewQuery, settingsQuery } from "../../lib/queries";
import { Button } from "../button";
import { ConfirmDialog } from "../confirm-dialog";
import { Select } from "../select";
import { Switch } from "../switch";
import { useCommand } from "../../lib/use-command";
import { choices, duration, type TimeSetting, type Unit } from "./options";
import { Group, Loaded, Row, useDone } from "./parts";
import { PasswordDialog, PinDialog, SecurityKeyDialog } from "./security-dialogs";
import { useSaveSettings } from "./use-save-settings";

type Dialog = "password" | "pin" | "key" | "remove-pin" | "remove-key" | null;

function UnlockMethods({ overview }: { overview: Overview }) {
  const [dialog, setDialog] = useState<Dialog>(null);
  const password = useDone();
  const removePin = useCommand("remove_pin");
  const removeKey = useCommand("remove_security_key");
  const close = () => setDialog(null);

  return (
    <Group title="Unlock">
      <Row label="Master password" detail={password.done ? "Changed" : null}>
        <Button size="sm" onClick={() => setDialog("password")}>
          Change
        </Button>
      </Row>
      <Row label="PIN" detail={overview.has_pin ? "Set" : "Not set"}>
        {overview.has_pin && (
          <Button size="sm" variant="ghost" onClick={() => setDialog("remove-pin")}>
            Remove
          </Button>
        )}
        <Button size="sm" onClick={() => setDialog("pin")}>
          {overview.has_pin ? "Change" : "Set PIN"}
        </Button>
      </Row>
      <Row label="Security key" detail={overview.has_security_key ? "Added" : "None"}>
        {overview.has_security_key ? (
          <Button size="sm" onClick={() => setDialog("remove-key")}>
            Remove
          </Button>
        ) : (
          <Button size="sm" icon="usb" onClick={() => setDialog("key")}>
            Add key
          </Button>
        )}
      </Row>

      <PasswordDialog open={dialog === "password"} onClose={close} onDone={password.mark} />
      <PinDialog open={dialog === "pin"} onClose={close} />
      <SecurityKeyDialog open={dialog === "key"} onClose={close} />
      <ConfirmDialog
        open={dialog === "remove-pin"}
        onClose={close}
        title="Remove the PIN?"
        confirmLabel="Remove PIN"
        danger
        onConfirm={() => removePin.run({})}
      />
      <ConfirmDialog
        open={dialog === "remove-key"}
        onClose={close}
        title="Remove the security key?"
        confirmLabel="Remove key"
        danger
        onConfirm={() => removeKey.run({})}
      />
    </Group>
  );
}

type TimeRowProps = {
  label: string;
  setting: TimeSetting;
  unit: Unit;
  settings: Settings;
  limit?: number;
};

function TimeRow({ label, setting, unit, settings, limit }: TimeRowProps) {
  const save = useSaveSettings();

  return (
    <Row label={label}>
      <Select
        label={label}
        className="w-40!"
        value={String(settings[setting])}
        options={choices(setting, settings[setting], limit).map((value) => ({
          value: String(value),
          label: duration(value, unit),
        }))}
        onChange={(value) => save({ [setting]: Number(value) })}
      />
    </Row>
  );
}

function Locking({ settings }: { settings: Settings }) {
  const save = useSaveSettings();
  const switches = [
    ["lock_on_screen_lock", "Lock when the screen locks"],
    ["lock_on_suspend", "Lock when the computer sleeps"],
  ] as const;

  return (
    <>
      <Group title="Auto-lock">
        <TimeRow
          label="Lock everything when idle for"
          setting="env_idle_minutes"
          unit="minutes"
          settings={settings}
        />
        <TimeRow
          label="Lock personal items when idle for"
          setting="personal_idle_minutes"
          unit="minutes"
          settings={settings}
          limit={settings.env_idle_minutes}
        />
        <TimeRow
          label="PIN or key works for"
          setting="quick_unlock_hours"
          unit="hours"
          settings={settings}
        />
        {switches.map(([setting, label]) => (
          <Row key={setting} label={label}>
            <Switch
              label={label}
              checked={settings[setting]}
              onChange={(checked) => save({ [setting]: checked })}
            />
          </Row>
        ))}
      </Group>
      <Group title="Values">
        <TimeRow
          label="Clear the clipboard after"
          setting="clipboard_seconds"
          unit="seconds"
          settings={settings}
        />
        <TimeRow
          label="Hide a revealed value after"
          setting="reveal_seconds"
          unit="seconds"
          settings={settings}
        />
      </Group>
    </>
  );
}

export function SecuritySettings() {
  const overview = useQuery(overviewQuery);
  const settings = useQuery(settingsQuery);

  return (
    <Loaded query={overview} skeleton={[3, 5, 2]}>
      {(current) => (
        <>
          <UnlockMethods overview={current} />
          <Loaded query={settings} skeleton={[5, 2]}>
            {(values) => <Locking settings={values} />}
          </Loaded>
        </>
      )}
    </Loaded>
  );
}
