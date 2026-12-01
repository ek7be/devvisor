import type { SelectHTMLAttributes } from "react";

export interface SelectOption {
  value: string;
  label: string;
}

interface Props extends Omit<SelectHTMLAttributes<HTMLSelectElement>, "children"> {
  options: SelectOption[];
}

/**
 * A native <select> with a drawn chevron. Keeps keyboard, form and screen-reader
 * behaviour intact while replacing the dated OS combobox look.
 */
export function Select({ options, className = "", ...rest }: Props) {
  return (
    <span className={`ui-select ${className}`.trim()}>
      <select {...rest}>
        {options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </select>
      <svg className="ui-select__chevron" viewBox="0 0 12 12" aria-hidden="true">
        <path d="m2.5 4.5 3.5 3.5 3.5-3.5" />
      </svg>
    </span>
  );
}
