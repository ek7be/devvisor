import { render, screen, fireEvent } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { SectionNav } from "./SectionNav";

describe("SectionNav", () => {
  it("lists only the active view's sections and reports selection", () => {
    const onChange = vi.fn();
    render(<SectionNav view="settings" active="general" onChange={onChange} />);

    expect(screen.getByRole("button", { name: "General settings" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(screen.queryByRole("button", { name: "Disk health" })).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Cleanup settings" }));
    expect(onChange).toHaveBeenCalledWith("cleanup-config");
    expect(screen.queryByRole("button", { name: "Auto cleanup" })).not.toBeInTheDocument();
  });

  it("hides the Containers segment when monitoring is off", () => {
    render(
      <SectionNav
        view="cleanup"
        active="disk-health"
        onChange={vi.fn()}
        showContainers={false}
      />,
    );

    expect(screen.getByRole("button", { name: "Disk health" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Containers" })).not.toBeInTheDocument();
  });
});
