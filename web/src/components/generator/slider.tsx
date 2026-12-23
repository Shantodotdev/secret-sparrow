import { useRef, type KeyboardEvent, type PointerEvent } from "react";

type SliderProps = {
  label: string;
  value: number;
  min: number;
  max: number;
  onChange: (value: number) => void;
};

/** A whole number on a track. Arrows step by one, Page keys by ten, Home and End jump. */
export function Slider({ label, value, min, max, onChange }: SliderProps) {
  const track = useRef<HTMLDivElement>(null);
  const share = (value - min) / (max - min);

  const set = (next: number) => {
    const clamped = Math.min(max, Math.max(min, Math.round(next)));
    if (clamped !== value) onChange(clamped);
  };

  const keyDown = (event: KeyboardEvent) => {
    const next = {
      ArrowRight: value + 1,
      ArrowUp: value + 1,
      ArrowLeft: value - 1,
      ArrowDown: value - 1,
      PageUp: value + 10,
      PageDown: value - 10,
      Home: min,
      End: max,
    }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    set(next);
  };

  const point = (event: PointerEvent) => {
    const box = track.current?.getBoundingClientRect();
    if (box) set(min + ((event.clientX - box.left) / box.width) * (max - min));
  };

  return (
    <div
      role="slider"
      tabIndex={0}
      aria-label={label}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={value}
      onKeyDown={keyDown}
      onPointerDown={(event) => {
        event.preventDefault();
        event.currentTarget.focus();
        event.currentTarget.setPointerCapture(event.pointerId);
        point(event);
      }}
      onPointerMove={(event) => {
        if (event.currentTarget.hasPointerCapture(event.pointerId)) point(event);
      }}
      className="group flex h-control-sm min-w-0 flex-1 cursor-pointer touch-none items-center rounded-full px-2"
    >
      <div ref={track} className="relative h-1.5 w-full rounded-full bg-selected">
        <div className="h-full rounded-full bg-focus" style={{ width: `${share * 100}%` }} />
        <span
          className="absolute top-1/2 size-4 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-focus bg-ink"
          style={{ left: `${share * 100}%` }}
        />
      </div>
    </div>
  );
}
