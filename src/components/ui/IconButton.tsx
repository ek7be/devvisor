import type { ButtonHTMLAttributes, ReactNode } from "react";
import type { ButtonVariant } from "./Button";

interface Props extends ButtonHTMLAttributes<HTMLButtonElement> {
  /** Accessible name and tooltip — icon-only buttons need both. */
  label: string;
  variant?: ButtonVariant;
  size?: "sm" | "md";
  children: ReactNode;
}

export function IconButton({
  label,
  variant = "default",
  size = "md",
  className = "",
  children,
  ...rest
}: Props) {
  return (
    <button
      type="button"
      className={`ui-icon-button ui-icon-button--${size} ui-button--${variant} ${className}`.trim()}
      aria-label={label}
      title={label}
      {...rest}
    >
      {children}
    </button>
  );
}
