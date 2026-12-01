import type { InputHTMLAttributes } from "react";
import type { LabelledControlProps } from "./Field";

interface Props extends Omit<InputHTMLAttributes<HTMLInputElement>, "type">, LabelledControlProps {
  compact?: boolean;
}

/** An accessible switch built on a real checkbox (role and name are preserved). */
export function Toggle({ label, hint, compact = false, className = "", ...rest }: Props) {
  return (
    <label className={`ui-toggle${compact ? " ui-toggle--compact" : ""} ${className}`.trim()}>
      <input type="checkbox" className="ui-toggle__input" {...rest} />
      <span className="ui-toggle__track" aria-hidden="true">
        <span className="ui-toggle__thumb" />
      </span>
      {(label !== undefined || hint !== undefined) && (
        <span className="ui-toggle__text">
          {label}
          {hint && <small>{hint}</small>}
        </span>
      )}
    </label>
  );
}
