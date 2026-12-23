import { useCallback, useEffect, useRef, useState, type KeyboardEvent } from "react";
import { usePresence } from "../../lib/hooks";
import { Button } from "../button";
import { Popover, type Anchor } from "../popover";
import {
  GeneratedStrength,
  GeneratedValue,
  GeneratorControls,
  useGenerator,
} from "./generator-parts";

type PanelProps = {
  anchor: Anchor;
  closing: boolean;
  onUse: (value: string) => void;
  onClose: (restore: boolean) => void;
};

function Panel({ anchor, closing, onUse, onClose }: PanelProps) {
  const generator = useGenerator();
  const dismiss = useCallback(() => onClose(false), [onClose]);
  const use = useRef<HTMLButtonElement>(null);
  const ready = generator.made !== null;

  // Focus goes to "Use password" once there is one, so Enter takes it.
  useEffect(() => {
    if (ready) use.current?.focus();
  }, [ready]);

  const keyDown = (event: KeyboardEvent) => {
    // Enter on a checkbox would submit the form around the popover.
    if (event.key === "Enter" && event.target instanceof HTMLInputElement) event.preventDefault();
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    onClose(true);
  };

  return (
    <Popover
      role="dialog"
      aria-label="Password generator"
      anchor={anchor}
      placement="bottom-end"
      closing={closing}
      onDismiss={dismiss}
      onKeyDown={keyDown}
      className="w-96 max-w-[calc(100vw-16px)] floating p-4"
    >
      <div className="flex flex-col gap-3">
        <GeneratedValue generator={generator} compact />
        <GeneratedStrength generator={generator} />
        <div className="flex justify-end gap-2">
          <Button icon="refresh" onClick={() => void generator.regenerate()}>
            New one
          </Button>
          <Button
            ref={use}
            variant="primary"
            disabled={!generator.made}
            onClick={() => {
              if (!generator.made) return;
              onUse(generator.made.value);
              onClose(true);
            }}
          >
            Use password
          </Button>
        </div>
        <GeneratorControls generator={generator} />
      </div>
    </Popover>
  );
}

/** A button that makes a password for the field beside it. */
export function GeneratorButton({ onUse }: { onUse: (value: string) => void }) {
  const button = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const { present, closing } = usePresence(open, 140);
  const close = useCallback((restore: boolean) => {
    setOpen(false);
    if (restore) button.current?.focus();
  }, []);

  return (
    <>
      <Button
        ref={button}
        iconOnly
        icon="wand"
        label="Generate password"
        aria-haspopup="dialog"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      />
      {present && <Panel anchor={button} closing={closing} onUse={onUse} onClose={close} />}
    </>
  );
}
