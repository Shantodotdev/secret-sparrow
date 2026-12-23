import type { Ref, TextareaHTMLAttributes } from "react";
import { useFieldProps } from "./field";

type TextareaProps = TextareaHTMLAttributes<HTMLTextAreaElement> & {
  mono?: boolean;
  ref?: Ref<HTMLTextAreaElement>;
};

/** A text field of several lines. */
export function Textarea({ mono, className = "", id, rows = 4, ...rest }: TextareaProps) {
  const field = useFieldProps(id);

  return (
    <div className={`field-box ${className}`}>
      <textarea
        spellCheck={false}
        rows={rows}
        {...rest}
        {...field}
        className={`w-full resize-y px-3 py-2 ${mono ? "font-mono text-sm" : ""}`}
      />
    </div>
  );
}
