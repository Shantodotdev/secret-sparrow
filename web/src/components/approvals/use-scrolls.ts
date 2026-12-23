import { useLayoutEffect, useRef, useState } from "react";

/** Whether the content of a box does not fit, so the box can say that there is more to see. */
export function useScrolls<Box extends HTMLElement>(content: string) {
  const box = useRef<Box>(null);
  const [scrolls, setScrolls] = useState(false);

  useLayoutEffect(() => {
    const element = box.current;
    if (!element) return;

    const measure = () => setScrolls(element.scrollHeight > element.clientHeight + 1);
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    measure();
    return () => observer.disconnect();
  }, [content]);

  return { box, scrolls };
}
