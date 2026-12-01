import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { systemMetrics } from "../test/fixtures";
import { expectNoSaveActions } from "../test/assertions";
import { Footer } from "./Footer";

const system = systemMetrics({
  memory_total_bytes: 32 * 1024 ** 3,
  memory_used_bytes: 24 * 1024 ** 3,
  memory_free_bytes: 8 * 1024 ** 3,
  disk_total_bytes: 500 * 1024 ** 3,
  disk_used_bytes: 360 * 1024 ** 3,
  disk_free_bytes: 140 * 1024 ** 3,
});

describe("Footer", () => {
  it("shows only the memory and storage readouts", () => {
    const { container } = render(
      <Footer system={system} onMemory={vi.fn()} onStorage={vi.fn()} />,
    );

    expect(screen.getByRole("button", { name: /Memory:/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Storage:/ })).toBeInTheDocument();
    expect(container.querySelector(".ui-footer")?.children).toHaveLength(1);
    expectNoSaveActions(/Save|Reset|Settings|Run now/);
  });

  it("navigates from the readouts", () => {
    const onMemory = vi.fn();
    const onStorage = vi.fn();
    render(<Footer system={system} onMemory={onMemory} onStorage={onStorage} />);

    screen.getByRole("button", { name: /Memory:/ }).click();
    screen.getByRole("button", { name: /Storage:/ }).click();
    expect(onMemory).toHaveBeenCalledTimes(1);
    expect(onStorage).toHaveBeenCalledTimes(1);
  });

  it("points the memory readout somewhere valid when containers are off", () => {
    render(
      <Footer
        system={system}
        onMemory={vi.fn()}
        onStorage={vi.fn()}
        memoryTarget="disk health"
      />,
    );
    expect(screen.getByRole("button", { name: /Memory:[\s\S]*Open disk health/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Open container cleanup/ })).not.toBeInTheDocument();
  });
});
