/** A preset is derived from the saved numbers, never persisted separately, so
 *  a hand-tuned config simply reads as the custom choice. */
export function derivePreset<TName extends string, TValues extends object>(
  values: TValues,
  presets: Partial<Record<TName, Partial<TValues>>>,
  custom: TName,
): TName {
  const matched = (Object.keys(presets) as TName[]).find((name) => {
    const preset = presets[name];
    if (!preset) return false;
    return (Object.keys(preset) as Array<keyof TValues>).every(
      (key) => values[key] === preset[key],
    );
  });
  return matched ?? custom;
}

/** Named choices plus the current value when it is outside them. */
export function presetOptions(
  values: number[],
  current: number,
  label: (value: number) => string,
): Array<{ value: string; label: string }> {
  const all = values.includes(current) ? values : [...values, current].sort((a, b) => a - b);
  return all.map((value) => ({ value: String(value), label: label(value) }));
}
