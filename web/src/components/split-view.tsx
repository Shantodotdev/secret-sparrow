import type { ReactNode } from "react";
import { useMediaQuery } from "../lib/hooks";
import { Drawer } from "./modal";

type SplitViewProps = {
  list: ReactNode;
  detail: ReactNode;
  /** Whether something is selected. */
  open: boolean;
  onClose: () => void;
  /** Names the detail drawer of a narrow window. */
  label: string;
};

/**
 * A list beside the detail of the chosen entry. Below 1100px the list takes the window and the
 * detail opens as a drawer. Each side scrolls on its own.
 */
export function SplitView({ list, detail, open, onClose, label }: SplitViewProps) {
  const wide = useMediaQuery("(min-width: 1100px)");

  return (
    <div className="flex min-h-0 flex-1 gap-3.5">
      <div
        className={`flex min-h-0 min-w-0 flex-col overflow-hidden panel ${wide ? "w-[clamp(320px,36%,560px)] shrink-0" : "flex-1"}`}
      >
        {list}
      </div>
      {wide ? (
        <div className="min-h-0 min-w-0 flex-1 overflow-y-auto panel">{detail}</div>
      ) : (
        <Drawer open={open} onClose={onClose} title={label}>
          {detail}
        </Drawer>
      )}
    </div>
  );
}
