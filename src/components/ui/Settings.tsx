import { useEffect, useState, type InputHTMLAttributes, type ReactNode } from "react";
import type { IconType } from "react-icons";
import { clamp, formatMinute } from "../../format";
import { presetOptions } from "../../utils/presets";
import { Badge, type BadgeTone } from "./Badge";
import { Field, HintField } from "./Field";
import { useHint } from "./Hint";
import { Toggle } from "./Toggle";

/** A labelled sub-section inside a Panel. Groups the dense settings pages
 *  without turning them into a wall of unrelated controls. */
export function SettingGroup({
  title,
  hint,
  hintText,
  Icon,
  action,
  children,
}: {
  title: string;
  hint?: string;
  /** Longer explanation revealed by hovering the group header. */
  hintText?: string;
  Icon?: IconType;
  /** A master control for the whole group, shown at the end of its header. */
  action?: ReactNode;
  children: ReactNode;
}) {
  const tip = useHint<HTMLElement>({ title, text: hintText });
  return (
    <section className="ui-group">
      <div className="ui-group-header" {...tip.focusEvents}>
        {Icon && (
          <span className="ui-group-icon">
            <Icon aria-hidden="true" />
          </span>
        )}
        <span className="ui-group-heading">
          <strong className="ui-hint-title" ref={tip.ref} {...tip.hoverEvents}>
            {title}
            {tip.tooltip}
          </strong>
          {hint && <small>{hint}</small>}
        </span>
        {action && <span className="ui-group-action">{action}</span>}
      </div>
      {children}
    </section>
  );
}

/** An icon, a title with optional description, and a trailing control.
 *  `stacked` drops the control below the text when it needs the full width,
 *  as a long segmented control does. */
export function SettingRow({
  title,
  description,
  hintText,
  Icon,
  control,
  stacked = false,
}: {
  title: string;
  description?: string;
  /** Longer explanation revealed by hovering the row. */
  hintText?: string;
  Icon?: IconType;
  control: ReactNode;
  stacked?: boolean;
}) {
  const tip = useHint<HTMLElement>({ title, text: hintText });
  return (
    <div className={`ui-setting-row${stacked ? " ui-setting-row--stacked" : ""}`} {...tip.focusEvents}>
      {Icon && (
        <span className="ui-setting-icon">
          <Icon aria-hidden="true" />
        </span>
      )}
      <span className="ui-setting-text">
        <strong className="ui-hint-title" ref={tip.ref} {...tip.hoverEvents}>
          {title}
          {tip.tooltip}
        </strong>
        {description && <small>{description}</small>}
      </span>
      <span className="ui-setting-control">{control}</span>
    </div>
  );
}

/** A switch row whose description follows the current on/off state. */
export function ToggleRow({
  title,
  description,
  onText,
  offText,
  hintText,
  Icon,
  checked,
  onChange,
  label,
}: {
  title: string;
  /** Static description, used when no on/off wording is supplied. */
  description?: string;
  /** Description shown while the switch is on. */
  onText?: string;
  /** Description shown while the switch is off. */
  offText?: string;
  hintText?: string;
  Icon?: IconType;
  checked: boolean;
  onChange: (checked: boolean) => void;
  /** Accessible name of the switch; defaults to the row title. */
  label?: string;
}) {
  const text =
    onText !== undefined || offText !== undefined ? (checked ? onText : offText) : description;
  return (
    <SettingRow
      title={title}
      description={text}
      hintText={hintText}
      Icon={Icon}
      control={
        <Toggle
          aria-label={label ?? title}
          checked={checked}
          onChange={(event) => onChange(event.target.checked)}
        />
      }
    />
  );
}

/** A `SettingRow` with a bounded number input. `scale` stores displayed units
 *  in smaller ones, e.g. 1000 for a millisecond setting shown in seconds. */
export function NumberRow({
  title,
  description,
  hintText,
  label,
  unit,
  value,
  min,
  max,
  step,
  scale,
  onChange,
}: {
  title: string;
  description?: string;
  hintText?: string;
  /** Accessible name of the input; defaults to the row title. */
  label?: string;
  unit?: string;
  value: number;
  min?: number;
  max?: number;
  step?: number;
  /** Stored units per displayed unit; scaled values are rounded. */
  scale?: number;
  onChange: (value: number) => void;
}) {
  const commit = (raw: string) => {
    const parsed = Number(raw);
    if (Number.isFinite(parsed)) onChange(scale ? Math.round(parsed * scale) : parsed);
  };
  return (
    <SettingRow
      title={title}
      description={description}
      hintText={hintText}
      control={
        <UnitNumber
          aria-label={label ?? title}
          unit={unit}
          type="number"
          min={min}
          max={max}
          step={step}
          value={scale ? value / scale : value}
          onChange={(event) => commit(event.target.value)}
        />
      }
    />
  );
}

/** A `SettingRow` whose control is a Stepper. */
export function StepperRow({
  title,
  description,
  hintText,
  label,
  value,
  min,
  max,
  step,
  unit,
  onChange,
}: {
  title: string;
  description?: string;
  hintText?: string;
  label?: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  unit: string;
  onChange: (value: number) => void;
}) {
  return (
    <SettingRow
      title={title}
      description={description}
      hintText={hintText}
      control={
        <Stepper
          label={label ?? title}
          value={value}
          min={min}
          max={max}
          step={step}
          unit={unit}
          onChange={onChange}
        />
      }
    />
  );
}

/** A bare number input with its unit suffix, for rows that supply the label. */
export function UnitNumber({ unit, ...rest }: { unit?: string } & InputHTMLAttributes<HTMLInputElement>) {
  return (
    <span className="ui-input-unit">
      <input className="ui-input" type="number" {...rest} />
      {unit && <span className="ui-input-unit__suffix" aria-hidden="true">{unit}</span>}
    </span>
  );
}

/** A number field with its unit shown inside the input. */
export function NumberField({
  label,
  hint,
  hintText,
  unit,
  ...rest
}: {
  label: string;
  hint?: string;
  hintText?: string;
  unit?: string;
} & InputHTMLAttributes<HTMLInputElement>) {
  return (
    <Field label={label} hint={hint} hintText={hintText}>
      <UnitNumber unit={unit} {...rest} />
    </Field>
  );
}

/** A time-of-day field backed by minutes since midnight (0-1439). */
export function TimeField({
  label,
  hint,
  hintText,
  value,
  onChange,
}: {
  label: string;
  hint?: string;
  hintText?: string;
  value: number;
  onChange: (minutes: number) => void;
}) {
  const text = formatMinute(value);
  return (
    <Field label={label} hint={hint} hintText={hintText}>
      <input
        className="ui-input"
        type="time"
        aria-label={label}
        value={text}
        onChange={(event) => {
          const [nextHours, nextMinutes] = event.target.value.split(":").map(Number);
          if (Number.isFinite(nextHours) && Number.isFinite(nextMinutes)) {
            onChange(nextHours * 60 + nextMinutes);
          }
        }}
      />
    </Field>
  );
}

/** Four or fewer short choices, shown inline instead of a native select. */
export function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
}: {
  value: T;
  options: Array<{ value: T; label: string; title?: string }>;
  onChange: (value: T) => void;
  label: string;
}) {
  return (
    <div className="ui-segmented" role="group" aria-label={label}>
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          title={option.title}
          aria-label={option.title}
          aria-pressed={value === option.value}
          onClick={() => onChange(option.value)}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

/** A labelled segmented control with a short hint and a hover explanation. */
export function SegmentedField<T extends string>({
  label,
  hint,
  hintText,
  controlLabel,
  value,
  options,
  onChange,
}: {
  label: ReactNode;
  hint?: ReactNode;
  hintText: string;
  controlLabel?: string;
  value: T;
  options: Array<{ value: T; label: string; title?: string }>;
  onChange: (value: T) => void;
}) {
  return (
    <HintField label={label} hint={hint} hintText={hintText}>
      <Segmented<T>
        label={controlLabel ?? (typeof label === "string" ? label : "")}
        value={value}
        options={options}
        onChange={onChange}
      />
    </HintField>
  );
}

/** One named choice that sets a group of coupled numbers at once. */
export function PresetPicker<T extends string>({
  label,
  controlLabel,
  hintText,
  hint,
  value,
  options,
  onChange,
}: {
  label: string;
  controlLabel: string;
  hintText: string;
  hint?: string;
  value: T;
  options: Array<{ value: T; label: string; title?: string }>;
  onChange: (value: T) => void;
}) {
  return (
    <SegmentedField
      label={label}
      hint={hint}
      hintText={hintText}
      controlLabel={controlLabel}
      value={value}
      options={options}
      onChange={onChange}
    />
  );
}

/** A preset picker inside its own titled group. */
export function PresetGroup<T extends string>({
  title,
  hint,
  hintText,
  Icon,
  label = "Preset",
  controlLabel,
  pickerHintText,
  description,
  value,
  options,
  onChange,
}: {
  title: string;
  hint?: string;
  hintText?: string;
  Icon?: IconType;
  label?: string;
  controlLabel: string;
  pickerHintText: string;
  description?: string;
  value: T;
  options: Array<{ value: T; label: string; title?: string }>;
  onChange: (value: T) => void;
}) {
  return (
    <SettingGroup title={title} hint={hint} hintText={hintText} Icon={Icon}>
      <PresetPicker
        label={label}
        controlLabel={controlLabel}
        hintText={pickerHintText}
        hint={description}
        value={value}
        options={options}
        onChange={onChange}
      />
    </SettingGroup>
  );
}

/** A stacked row offering named presets plus a number field for custom values. */
export function SegmentedNumberRow({
  title,
  description,
  hintText,
  label,
  value,
  presets,
  formatLabel,
  customLabel,
  customUnit,
  customMin,
  customMax,
  onChange,
}: {
  title: string;
  description?: string;
  hintText?: string;
  label?: string;
  value: number;
  presets: number[];
  formatLabel: (value: number) => string;
  customLabel: string;
  customUnit: string;
  customMin: number;
  customMax: number;
  onChange: (value: number) => void;
}) {
  return (
    <SettingRow
      title={title}
      description={description}
      hintText={hintText}
      stacked
      control={
        <div className="ui-control-stack">
          <Segmented
            label={label ?? title}
            value={String(value)}
            options={presetOptions(presets, value, formatLabel)}
            onChange={(next) => onChange(Number(next))}
          />
          {!presets.includes(value) && (
            <UnitNumber
              aria-label={customLabel}
              unit={customUnit}
              type="number"
              min={customMin}
              max={customMax}
              value={value}
              onChange={(event) => onChange(Number(event.target.value))}
            />
          )}
        </div>
      }
    />
  );
}

/** Compact toggle for a long list of independent options. */
export function CheckChip({
  label,
  title,
  checked,
  onChange,
}: {
  label: string;
  title?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <button
      type="button"
      className="ui-chip-toggle"
      title={title}
      aria-pressed={checked}
      onClick={() => onChange(!checked)}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d="m3.5 8.5 3 3 6-6.5" />
      </svg>
      {label}
    </button>
  );
}

/** A slider for the common range paired with a number field for precision.
 *  `preview` shows live context — a gauge, a consequence, a comparison. */
export function RangeField({
  label,
  hint,
  hintText,
  unit,
  value,
  min,
  max,
  step,
  onChange,
  preview,
  sliderMin,
  sliderMax,
}: {
  label: string;
  hint?: string;
  hintText?: string;
  unit: string;
  value: number;
  min: number;
  max: number;
  step: number;
  onChange: (value: number) => void;
  preview?: ReactNode;
  /** Narrower display range for the slider; the number field keeps min/max. */
  sliderMin?: number;
  sliderMax?: number;
}) {
  const [text, setText] = useState(String(value));
  useEffect(() => setText(String(value)), [value]);
  const lo = sliderMin ?? min;
  const hi = sliderMax ?? max;
  const sliderValue = clamp(value, lo, hi);

  const commit = (raw: string) => {
    setText(raw);
    const parsed = Number(raw);
    if (raw.trim() !== "" && Number.isFinite(parsed)) {
      onChange(clamp(parsed, min, max));
    }
  };

  return (
    <Field label={label} hint={hint} hintText={hintText}>
      <div className="ui-range">
        <input
          className="ui-range__slider"
          type="range"
          aria-label={label}
          min={lo}
          max={hi}
          step={step}
          value={sliderValue}
          onChange={(event) => onChange(Number(event.target.value))}
        />
        <span className="ui-input-unit ui-range__number">
          <input
            className="ui-input"
            type="number"
            aria-label={`${label} value`}
            min={min}
            max={max}
            step={step}
            value={text}
            onChange={(event) => commit(event.target.value)}
            onBlur={() => setText(String(value))}
          />
          <span className="ui-input-unit__suffix" aria-hidden="true">{unit}</span>
        </span>
      </div>
      {preview && <div className="ui-range__preview">{preview}</div>}
    </Field>
  );
}

/** A free-space bar with the trigger point marked at a quarter of its window.
 *  The window scales with the threshold, so the marker never crowds the edge. */
export function StorageGauge({
  thresholdGb,
  freeGb,
}: {
  thresholdGb: number;
  freeGb: number;
}) {
  const window = Math.max(thresholdGb * 4, 1);
  const now = freeGb > 0 ? Math.min(100, (freeGb / window) * 100) : 0;
  const low = freeGb > 0 && freeGb <= thresholdGb;
  return (
    <div
      className="ui-gauge"
      role="img"
      aria-label={`${freeGb.toFixed(1)} GB free; trigger at ${thresholdGb} GB`}
    >
      <span className={`ui-gauge__fill${low ? " ui-gauge__fill--low" : ""}`} style={{ width: `${now}%` }} />
      <span className="ui-gauge__marker" style={{ left: "25%" }} aria-hidden="true" />
      <span className="ui-gauge__now" style={{ left: `${now}%` }} aria-hidden="true" />
      <span className="ui-gauge__label ui-gauge__label--marker">trigger {thresholdGb} GB</span>
      <span className="ui-gauge__label ui-gauge__label--now">{freeGb.toFixed(1)} GB free</span>
    </div>
  );
}

/** Compact −/value/+ control for a bounded integer setting. */
export function Stepper({
  label,
  value,
  min,
  max,
  step = 1,
  unit,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  unit: string;
  onChange: (value: number) => void;
}) {
  const bound = (next: number) => clamp(next, min, max);
  return (
    <div className="ui-stepper" role="group" aria-label={label}>
      <button
        type="button"
        aria-label={`Decrease ${label}`}
        disabled={value <= min}
        onClick={() => onChange(bound(value - step))}
      >
        −
      </button>
      <span className="ui-stepper__value">
        {value}<small>{unit}</small>
      </span>
      <button
        type="button"
        aria-label={`Increase ${label}`}
        disabled={value >= max}
        onClick={() => onChange(bound(value + step))}
      >
        +
      </button>
    </div>
  );
}

/** A state badge with a one-line explanation, used for live status previews. */
export function StatusStrip({
  tone,
  label,
  title,
  detail,
}: {
  tone: BadgeTone;
  label: string;
  title: string;
  detail?: ReactNode;
}) {
  return (
    <div className={`ui-status-strip ui-status-strip--${tone}`}>
      <Badge tone={tone}>{label}</Badge>
      <span className="ui-status-strip__text">
        <strong>{title}</strong>
        {detail && <small>{detail}</small>}
      </span>
    </div>
  );
}
