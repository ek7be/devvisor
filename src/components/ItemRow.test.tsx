import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { ItemRow } from "./ItemRow";
import { item } from "../test/fixtures";
import { propsFactory } from "../test/props";

const buildProps = propsFactory<typeof ItemRow>({
  item: item(),
  onAction: vi.fn(),
  history: [
    { at_unix: 1, cpu_pct: 10, mem_bytes: 100 },
    { at_unix: 2, cpu_pct: 40, mem_bytes: 200 },
  ],
  expanded: true,
});

describe("ItemRow monitoring details", () => {
  it("shows named dependencies and child PID chips", () => {
    render(
      <ItemRow {...buildProps({
        item: item({
          relations: {
            group: null,
            group_label: null,
            ports: [],
            links: [],
            dependencies: [{ port: 5432, label: "Postgres" }],
          },
          child_pids: [5100, 5101],
        }),
      })} />,
    );
    expect(screen.getByText("Depends on")).toBeTruthy();
    expect(screen.getByText("Postgres")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Copy child PID 5100" })).toBeTruthy();
  });

  it("renders a sparkline once there are two samples and links the toggle", () => {
    render(<ItemRow {...buildProps()} />);
    expect(screen.getByRole("img", { name: /CPU trend/ })).toBeTruthy();
    const toggle = screen.getByRole("button", { expanded: true });
    expect(toggle.getAttribute("aria-controls")).toBe("item-details-server-4242-3000");
  });

  it("renders labelled stack edges", () => {
    render(<ItemRow {...buildProps({ dependencyEdges: ["Postgres → db"] })} />);
    expect(screen.getByText("Stack edges")).toBeTruthy();
    expect(screen.getByText("Postgres → db")).toBeTruthy();
  });
});

describe("ItemRow in the wide surface", () => {
  it("selects instead of expanding when a select callback is provided", () => {
    const onSelect = vi.fn();
    const onToggleExpanded = vi.fn();
    const { container } = render(
      <ItemRow {...buildProps({ onSelect, onToggleExpanded, selected: true })} />,
    );
    const rowButton = screen.getByRole("button", { current: true });
    fireEvent.click(rowButton);
    expect(onSelect).toHaveBeenCalledTimes(1);
    expect(onToggleExpanded).not.toHaveBeenCalled();
    expect(container.querySelector(".ui-details")).toBeNull();
    expect(rowButton.hasAttribute("aria-expanded")).toBe(false);
    expect(container.querySelector(".ui-list-row.is-selected")).toBeTruthy();
  });
});
