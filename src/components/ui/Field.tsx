import type { ReactNode } from "react";
import { useHint } from "./Hint";

/** The label/hint vocabulary shared by every labelled control. */
export interface LabelledControlProps {
  label?: ReactNode;
  hint?: ReactNode;
  /** Longer explanation revealed by hovering the label text. */
  hintText?: string;
  hintTitle?: string;
}

interface Props extends LabelledControlProps {
  label: ReactNode;
  children: ReactNode;
  className?: string;
}

/** Label + optional hint + one control. The control is named through the
 *  wrapping label; hovering only the text reveals the longer explanation. */
export function Field({ label, hint, hintText, hintTitle, children, className = "" }: Props) {
  const tip = useHint<HTMLElement>({
    title: hintTitle ?? (typeof label === "string" ? label : "this setting"),
    text: hintText,
  });
  return (
    <label className={`ui-field ${className}`.trim()} {...tip.focusEvents}>
      <span className="ui-field__label">
        <strong className="ui-hint-title" ref={tip.ref} {...tip.hoverEvents}>
          {label}
          {tip.tooltip}
        </strong>
        {hint && <small className="ui-field__hint">{hint}</small>}
      </span>
      {children}
    </label>
  );
}

/** The same label-and-control layout without label semantics, for grouped
 *  controls that carry their own `aria-label` (Segmented, for example). */
export function HintField({
  label,
  hint,
  hintText,
  children,
}: LabelledControlProps & {
  label: ReactNode;
  hintText: string;
  children: ReactNode;
}) {
  const tip = useHint<HTMLElement>({
    title: typeof label === "string" ? label : "this setting",
    text: hintText,
  });
  return (
    <div className="ui-field" {...tip.focusEvents}>
      <span className="ui-field__label">
        <strong className="ui-hint-title" ref={tip.ref} {...tip.hoverEvents}>
          {label}
          {tip.tooltip}
        </strong>
        {hint && <small className="ui-field__hint">{hint}</small>}
      </span>
      {children}
    </div>
  );
}
