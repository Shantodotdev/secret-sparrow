import type { ReactNode } from "react";
import { Logo } from "../logo";

type GateFrameProps = {
  title: string;
  children: ReactNode;
  /** The logo is left out where the height is needed for a form. */
  logo?: boolean;
  /** "wide" fits long values such as a secret key. */
  width?: "narrow" | "wide";
  /** Above the title, such as the steps of the first run. */
  top?: ReactNode;
};

/** A screen without the sidebar: the logo, a heading and one column in the middle. */
export function GateFrame({ title, children, logo = true, width = "narrow", top }: GateFrameProps) {
  return (
    <main className="h-full overflow-y-auto">
      <div className="flex min-h-full flex-col items-center justify-center gap-5 px-6 py-8 [@media(max-height:560px)]:gap-2.5 [@media(max-height:560px)]:py-4">
        {top}
        {logo && <Logo size={64} className="[@media(max-height:560px)]:size-11" />}
        <h1 className="text-center text-2xl!">{title}</h1>
        <div
          className={`flex w-full flex-col items-stretch ${width === "wide" ? "max-w-110" : "max-w-85"}`}
        >
          {children}
        </div>
      </div>
    </main>
  );
}
