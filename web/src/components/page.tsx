import type { ReactNode } from "react";

type PageProps = {
  children: ReactNode;
  /** "readable" keeps forms and text narrow on wide windows. */
  width?: "full" | "readable";
  /** The content fills the window and scrolls inside its own panels. */
  fill?: boolean;
};

/** The frame of a screen: the padding and the one vertical scroll. */
export function Page({ children, width = "full", fill }: PageProps) {
  return (
    <div className={`h-full min-h-0 ${fill ? "overflow-hidden" : "overflow-y-auto"}`}>
      <div
        className={`flex min-w-0 flex-col gap-4 px-7 pt-6 pb-7 max-split:px-5 ${fill ? "h-full" : ""} ${width === "readable" ? "max-w-200" : ""}`}
      >
        {children}
      </div>
    </div>
  );
}
