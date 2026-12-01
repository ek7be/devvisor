import type { InputHTMLAttributes } from "react";
import type { LabelledControlProps } from "./Field";

type Props = Omit<InputHTMLAttributes<HTMLInputElement>, "type"> & LabelledControlProps;

/** A styled checkbox that still reports role="checkbox" with its label as name. */
export function Checkbox({ label, className = "", ...rest }: Props) {
  return (
    <label className={`ui-check ${className}`.trim()}>
      <input type="checkbox" className="ui-check__input" {...rest} />
      <span className="ui-check__box" aria-hidden="true">
        <svg viewBox="0 0 16 16">
          <path d="m3.5 8.5 3 3 6-6.5" />
        </svg>
      </span>
      {label}
    </label>
  );
}
