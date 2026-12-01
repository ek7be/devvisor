import { describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/react";
import { Sparkline } from "./Sparkline";
import type { MetricSample } from "../../types";

const sample = (cpu: number, mem: number): MetricSample => ({
  at_unix: 1,
  cpu_pct: cpu,
  mem_bytes: mem,
});

describe("Sparkline", () => {
  it("renders nothing until there are two samples", () => {
    const { container } = render(<Sparkline samples={[sample(10, 100)]} />);
    expect(container.querySelector("svg")).toBeNull();
  });

  it("draws a labelled polyline for a CPU trend", () => {
    render(<Sparkline samples={[sample(10, 100), sample(50, 200), sample(30, 150)]} />);
    const chart = screen.getByRole("img", { name: /CPU trend over the last 3 samples/ });
    expect(chart.querySelector("polyline")?.getAttribute("points")?.split(" ")).toHaveLength(3);
  });

  it("supports the memory series with an explicit label", () => {
    render(
      <Sparkline
        samples={[sample(10, 100), sample(20, 400)]}
        metric="memory"
        label="Memory usage"
      />,
    );
    expect(screen.getByRole("img", { name: "Memory usage" })).toBeTruthy();
  });
});
