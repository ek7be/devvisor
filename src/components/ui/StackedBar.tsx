/** Opacity for one segment of a stacked bar, from faint to strong. Exported so
 *  a legend can match its swatches to the bar without duplicating the scale. */
export function stackedShade(index: number, count: number): number {
  return count <= 1 ? 1 : 0.35 + (index / (count - 1)) * 0.6;
}

export interface StackedSegment {
  id: string;
  /** Accessible name and tooltip, including any value the caller wants shown. */
  label: string;
  value: number;
}

/** One thin line split into proportional chunks. Chunks are real controls when
 *  `onSelect` is given, so hover tooltips and keyboard focus both work; without
 *  it the bar is a labelled, decorative summary. */
export function StackedBar({
  segments,
  label,
  activeId,
  onSelect,
}: {
  segments: StackedSegment[];
  label: string;
  activeId?: string | null;
  onSelect?: (id: string) => void;
}) {
  const visible = segments.filter((segment) => segment.value > 0);
  const total = visible.reduce((sum, segment) => sum + segment.value, 0);
  if (total <= 0) return null;

  return (
    <div className="ui-stacked-bar" role="group" aria-label={label}>
      {visible.map((segment, index) => {
        const active = activeId === segment.id;
        const style = {
          flexGrow: segment.value,
          opacity: active ? 1 : stackedShade(index, visible.length),
        };
        return onSelect ? (
          <button
            key={segment.id}
            type="button"
            className={active ? "is-active" : undefined}
            style={style}
            title={segment.label}
            aria-label={segment.label}
            aria-pressed={active}
            onClick={() => onSelect(segment.id)}
          />
        ) : (
          <span
            key={segment.id}
            className={active ? "is-active" : undefined}
            style={style}
            title={segment.label}
            role="img"
            aria-label={segment.label}
          />
        );
      })}
    </div>
  );
}
