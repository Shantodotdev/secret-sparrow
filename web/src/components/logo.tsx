import mark from "../assets/logo.svg";

/** The app's mark. */
export function Logo({ size = 48, className = "" }: { size?: number; className?: string }) {
  return (
    <img
      src={mark}
      width={size}
      height={size}
      alt="Secret Sparrow"
      className={`shrink-0 ${className}`}
    />
  );
}
