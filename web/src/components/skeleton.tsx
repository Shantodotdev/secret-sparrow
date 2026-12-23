/*
 * Placeholders in the shape of what is coming, so nothing moves when it arrives.
 */

/** One grey bar; size it with classes. */
export function Bone({ className = "" }: { className?: string }) {
  return <span aria-hidden className={`block animate-pulse rounded-sm bg-selected ${className}`} />;
}

const WIDTHS = ["w-2/5", "w-1/3", "w-1/2", "w-1/4", "w-2/5", "w-1/3"];
const widthAt = (index: number) => WIDTHS[index % WIDTHS.length]!;

/** Rows of a list. */
export function SkeletonRows({ rows = 6 }: { rows?: number }) {
  return (
    <div aria-busy="true" aria-label="Loading">
      {Array.from({ length: rows }, (_, index) => (
        <div key={index} className="flex h-row items-center gap-3 px-3">
          <Bone className="size-4 rounded-full" />
          <Bone className={`h-3 ${widthAt(index)}`} />
          <Bone className="ml-auto h-3 w-14" />
        </div>
      ))}
    </div>
  );
}

/** A row of stat cards. */
export function SkeletonCards({ count = 4 }: { count?: number }) {
  return (
    <div aria-hidden className="grid grid-cols-[repeat(auto-fit,minmax(180px,1fr))] gap-3.5">
      {Array.from({ length: count }, (_, index) => (
        <div key={index} className="panel px-4.5 py-3.5">
          <Bone className="my-1 h-3 w-24" />
          <Bone className="mt-3 mb-2 h-6 w-12" />
        </div>
      ))}
    </div>
  );
}

/** A panel with a title and rows. */
export function SkeletonPanel({ rows = 5, className = "" }: { rows?: number; className?: string }) {
  return (
    <div className={`overflow-hidden panel px-1.5 pt-4.5 pb-2 ${className}`}>
      <Bone className="mx-3 mb-3 h-4 w-40" />
      <SkeletonRows rows={rows} />
    </div>
  );
}

/** Labels and fields of a form or a detail pane. */
export function SkeletonFields({ fields = 4 }: { fields?: number }) {
  return (
    <div aria-busy="true" aria-label="Loading" className="grid gap-5">
      {Array.from({ length: fields }, (_, index) => (
        <div key={index}>
          <Bone className="mb-2 h-3 w-20" />
          <Bone className="h-control w-full" />
        </div>
      ))}
    </div>
  );
}
