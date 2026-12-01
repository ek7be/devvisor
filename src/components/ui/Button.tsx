import { forwardRef, type ButtonHTMLAttributes, type ReactNode } from "react";

export type ButtonVariant = "default" | "primary" | "danger" | "solid-danger" | "ghost";

interface Props extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: "sm" | "md";
  loading?: boolean;
  icon?: ReactNode;
}

/** The single button style used across every view. The ref is forwarded so a
 *  dialog can move initial focus to a specific button (e.g. Cancel). */
export const Button = forwardRef<HTMLButtonElement, Props>(function Button(
  { variant = "default", size = "md", loading = false, icon, className = "", children, disabled, ...rest },
  ref,
) {
  return (
    <button
      ref={ref}
      type="button"
      className={`ui-button ui-button--${variant} ui-button--${size} ${className}`.trim()}
      disabled={disabled || loading}
      {...rest}
    >
      {icon && <span className="ui-button__icon">{icon}</span>}
      {children}
    </button>
  );
});
