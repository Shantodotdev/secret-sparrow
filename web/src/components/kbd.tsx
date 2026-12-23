/** One key, as printed on the keyboard. */
export function Kbd({ children }: { children: string }) {
  return (
    <kbd className="inline-flex h-5 min-w-5 shrink-0 items-center justify-center rounded-xs border border-line-strong bg-raised px-1.5 font-mono text-xs text-soft">
      {children}
    </kbd>
  );
}
