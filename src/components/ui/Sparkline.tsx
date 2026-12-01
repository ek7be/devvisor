import type { MetricSample } from "../../types";

interface Props {
  samples: MetricSample[];
  /** Which series to plot. Memory is normalised against the largest sample. */
  metric?: "cpu" | "memory";
  label?: string;
  width?: number;
  height?: number;
}

/** A tiny inline-SVG trend line. No chart library, no axes, no interaction —
 *  just enough shape to see whether a server is heating up. */
export function Sparkline({
  samples,
  metric = "cpu",
  label,
  width = 96,
  height = 20,
}: Props) {
  if (samples.length < 2) return null;
  const values = samples.map((sample) =>
    metric === "cpu" ? sample.cpu_pct : sample.mem_bytes as number,
  );
  const max = Math.max(...values, 1);
  const min = Math.min(...values, 0);
  const span = Math.max(max - min, 1);
  const points = values
    .map((value, index) => {
      const x = (index / (values.length - 1)) * (width - 2) + 1;
      const y = height - 1 - ((value - min) / span) * (height - 2);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
  const accessible =
    label ?? `${metric === "cpu" ? "CPU" : "Memory"} trend over the last ${samples.length} samples`;
  return (
    <svg
      className="ui-sparkline"
      viewBox={`0 0 ${width} ${height}`}
      width={width}
      height={height}
      role="img"
      aria-label={accessible}
      preserveAspectRatio="none"
    >
      <polyline points={points} fill="none" stroke="currentColor" strokeWidth="1.5" />
    </svg>
  );
}
