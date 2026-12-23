/** A ring that turns while something runs. */
export function Spinner({ size = 16 }: { size?: number }) {
  return (
    <span
      aria-hidden
      style={{ width: size, height: size }}
      className="spinner inline-block shrink-0 animate-spin rounded-full border-2 border-current border-r-transparent"
    />
  );
}
