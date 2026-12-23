import type { ReactNode } from "react";
import { Logo } from "../logo";

/** A screen without the sidebar: the logo, a heading and one column in the middle. */
export function GateFrame({ title, children }: { title: string; children: ReactNode }) {
  return (
    <main className="h-full overflow-y-auto">
      <div className="flex min-h-full flex-col items-center justify-center gap-5 px-6 py-10">
        <Logo size={64} />
        <h1 className="text-center text-2xl!">{title}</h1>
        <div className="flex w-full max-w-85 flex-col items-stretch">{children}</div>
      </div>
    </main>
  );
}
