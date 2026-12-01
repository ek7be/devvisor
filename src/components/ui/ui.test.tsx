import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import {
  Badge,
  Button,
  CategoryMatrix,
  CheckChip,
  Checkbox,
  ConfirmShell,
  Empty,
  LineRow,
  NumberField,
  NumberRow,
  Output,
  ProgressBar,
  ReclaimValue,
  Segmented,
  SegmentedNumberRow,
  PlanStatus,
  Select,
  SettingGroup,
  StatusDot,
  SettingRow,
  StackedBar,
  StepperRow,
  Toggle,
  ToggleRow,
} from "./index";

describe("UI primitives", () => {
  it("Button applies its variant and supports a loading state", () => {
    const onClick = vi.fn();
    const { rerender } = render(
      <Button variant="primary" onClick={onClick}>
        Save
      </Button>,
    );
    const button = screen.getByRole("button", { name: "Save" });
    expect(button).toHaveClass("ui-button--primary");
    fireEvent.click(button);
    expect(onClick).toHaveBeenCalledTimes(1);

    rerender(<Button loading>Save</Button>);
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
  });

  it("Toggle keeps the checkbox role and accessible name", () => {
    const onChange = vi.fn();
    render(<Toggle label="Health probes" hint="loopback only" checked={false} onChange={onChange} />);
    const toggle = screen.getByRole("checkbox", { name: /Health probes/ });
    expect(toggle).not.toBeChecked();
    fireEvent.click(toggle);
    expect(onChange).toHaveBeenCalledTimes(1);
  });

  it("Checkbox keeps the checkbox role and accessible name", () => {
    render(<Checkbox label="Tool caches" checked onChange={() => {}} />);
    expect(screen.getByRole("checkbox", { name: "Tool caches" })).toBeChecked();
  });

  it("Select renders its options as a native combobox", () => {
    render(
      <Select
        aria-label="Sort"
        options={[
          { value: "port", label: "Port" },
          { value: "cpu", label: "CPU" },
        ]}
      />,
    );
    expect(screen.getByRole("combobox", { name: "Sort" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "CPU" })).toBeInTheDocument();
  });

  it("ProgressBar exposes its value to assistive technology", () => {
    render(<ProgressBar value={3} max={4} />);
    const bar = screen.getByRole("progressbar");
    expect(bar).toHaveAttribute("aria-valuenow", "3");
    expect(bar).toHaveAttribute("aria-valuemax", "4");
  });

  it("Badge renders its tone", () => {
    render(<Badge tone="success">Armed</Badge>);
    expect(screen.getByText("Armed")).toHaveClass("ui-badge--success");
  });

  it("Empty renders a consistent muted message", () => {
    render(<Empty>Nothing here yet</Empty>);
    expect(screen.getByText("Nothing here yet")).toHaveClass("ui-empty");
  });

  it("NumberField shows its unit inside the input", () => {
    render(<NumberField label="Cooldown" unit="h" value={12} onChange={() => {}} />);
    expect(screen.getByRole("spinbutton", { name: "Cooldown" })).toBeInTheDocument();
    expect(screen.getByText("h")).toHaveClass("ui-input-unit__suffix");
  });

  it("Segmented reports the chosen option", () => {
    const onChange = vi.fn();
    render(
      <Segmented
        label="Sort"
        value="port"
        options={[{ value: "port", label: "Port" }, { value: "cpu", label: "CPU" }]}
        onChange={onChange}
      />,
    );
    const port = screen.getByRole("button", { name: "Port" });
    expect(port).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(screen.getByRole("button", { name: "CPU" }));
    expect(onChange).toHaveBeenCalledWith("cpu");
  });

  it("StackedBar splits a line into proportional, labelled chunks", () => {
    const onSelect = vi.fn();
    const { rerender } = render(
      <StackedBar
        label="Share by project"
        segments={[
          { id: "a", label: "A — 3 GB", value: 3 },
          { id: "b", label: "B — 1 GB", value: 1 },
          { id: "c", label: "C — empty", value: 0 },
        ]}
        onSelect={onSelect}
      />,
    );
    const a = screen.getByRole("button", { name: "A — 3 GB" });
    const b = screen.getByRole("button", { name: "B — 1 GB" });
    expect(screen.queryByRole("button", { name: "C — empty" })).not.toBeInTheDocument();
    expect(Number(a.style.flexGrow)).toBeGreaterThan(Number(b.style.flexGrow));
    fireEvent.click(b);
    expect(onSelect).toHaveBeenCalledWith("b");

    rerender(
      <StackedBar
        label="Share by project"
        activeId="b"
        segments={[
          { id: "a", label: "A — 3 GB", value: 3 },
          { id: "b", label: "B — 1 GB", value: 1 },
        ]}
        onSelect={onSelect}
      />,
    );
    expect(screen.getByRole("button", { name: "B — 1 GB" })).toHaveAttribute("aria-pressed", "true");
  });

  it("StackedBar is decorative without a selection handler", () => {
    render(
      <StackedBar
        label="Share by project"
        segments={[{ id: "a", label: "A — 3 GB", value: 3 }]}
      />,
    );
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(screen.getByRole("img", { name: "A — 3 GB" })).toBeInTheDocument();
  });

  it("SettingGroup places a master action in its header", () => {
    render(
      <SettingGroup title="Automatic sweeper" action={<button type="button">Master</button>}>
        <p>policy</p>
      </SettingGroup>,
    );
    const action = screen.getByRole("button", { name: "Master" });
    expect(action.closest(".ui-group-header")).toHaveTextContent("Automatic sweeper");
    expect(screen.getByText("policy")).toBeInTheDocument();
  });

  it("SettingRow and Field reveal hints on hover without adding icons or changing control names", () => {
    render(
      <>
        <SettingRow
          title="Refresh interval"
          hintText="A longer explanation of full scans."
          control={<span>control</span>}
        />
        <NumberField
          label="Cooldown"
          unit="h"
          value={12}
          hintText="A longer explanation of cooling down."
          onChange={() => {}}
        />
      </>,
    );
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(screen.getByRole("spinbutton", { name: "Cooldown" })).toBeInTheDocument();
    expect(screen.getByText("Refresh interval")).toHaveClass("ui-hint-title");
    expect(screen.getByText("Cooldown")).toHaveClass("ui-hint-title");

    fireEvent.focus(screen.getByText("Refresh interval").closest(".ui-setting-row")!);
    expect(screen.getByRole("tooltip")).toHaveTextContent("A longer explanation of full scans.");
    fireEvent.keyDown(window, { key: "Escape" });

    fireEvent.focus(screen.getByRole("spinbutton", { name: "Cooldown" }));
    expect(screen.getByRole("tooltip")).toHaveTextContent("A longer explanation of cooling down.");
  });

  it("CheckChip toggles its pressed state", () => {
    const onChange = vi.fn();
    render(<CheckChip label="npm" checked onChange={onChange} />);
    const chip = screen.getByRole("button", { name: "npm" });
    expect(chip).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(chip);
    expect(onChange).toHaveBeenCalledWith(false);
  });

  it("CategoryMatrix reports each mode independently and marks blocked cells", () => {
    const onChange = vi.fn();
    render(
      <CategoryMatrix
        rows={[
          { id: "cache", label: "Tool caches", manual: true, auto: false },
          { id: "artifact", label: "Build output", manual: "always", auto: true },
          { id: "git", label: "Git worktrees", note: "high risk", manual: true, auto: "blocked" },
        ]}
        onChange={onChange}
      />,
    );
    const manual = screen.getByRole("button", { name: "Tool caches — manual sweep" });
    const auto = screen.getByRole("button", { name: "Tool caches — automatic cleanup" });
    expect(manual).toHaveAttribute("aria-pressed", "true");
    expect(auto).toHaveAttribute("aria-pressed", "false");
    fireEvent.click(auto);
    expect(onChange).toHaveBeenCalledWith("cache", "auto", true);

    expect(
      screen.getByRole("img", { name: "Build output — manual sweep — always included" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("img", {
        name: "Git worktrees — automatic cleanup — never removed automatically",
      }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Git worktrees — automatic cleanup" }),
    ).not.toBeInTheDocument();
  });

  it("CategoryMatrix reveals a row hint on focus", () => {
    render(
      <CategoryMatrix
        rows={[
          {
            id: "cache",
            label: "Tool caches",
            hintText: "Reproducible download caches.",
            manual: true,
            auto: false,
          },
        ]}
        onChange={() => {}}
      />,
    );
    const row = screen.getByRole("rowheader", { name: "Tool caches" }).closest("tr")!;
    fireEvent.focus(row);
    expect(screen.getByRole("tooltip")).toHaveTextContent("Reproducible download caches.");
  });

  it("Output renders captured lines and flags a timed-out command", () => {
    const { container } = render(
      <Output
        title="Logs · app"
        command="tail -n 20 app.log"
        lines={["first", "second"]}
        timedOut
      />,
    );
    expect(screen.getByText("Logs · app")).toBeInTheDocument();
    expect(container.querySelector("pre")?.textContent).toBe("first\nsecond");
    expect(screen.getByText("timed out")).toBeInTheDocument();
  });

  it("StatusDot gives raw statuses human-readable accessible names", () => {
    render(<StatusDot status="exited" />);
    expect(screen.getByRole("img", { name: "Exited" })).toBeInTheDocument();
  });

  it("PlanStatus exposes a refresh as aria-busy", () => {
    const { rerender } = render(<PlanStatus refreshing refreshedAt={0} />);
    expect(screen.getByText("Updating estimate…").closest("[aria-busy]")).toHaveAttribute(
      "aria-busy",
      "true",
    );
    rerender(<PlanStatus refreshing={false} refreshedAt={0} />);
    expect(document.querySelector("[aria-busy]")).toHaveAttribute("aria-busy", "false");
  });

  it("Output exposes a live badge, search and copy/clear controls", () => {
    const onCopy = vi.fn();
    const onClear = vi.fn();
    const { container } = render(
      <Output
        title="Logs · app"
        command="tail app.log"
        lines={["error one", "all good"]}
        live
        onCopy={onCopy}
        onClear={onClear}
        onStop={() => {}}
      />,
    );
    expect(screen.getByRole("status")).toHaveTextContent("Live");
    fireEvent.change(screen.getByRole("searchbox", { name: "Search Logs · app" }), {
      target: { value: "error" },
    });
    expect(container.querySelector("pre")?.textContent).toBe("error one");
    fireEvent.click(screen.getByRole("button", { name: "Copy" }));
    fireEvent.click(screen.getByRole("button", { name: "Clear" }));
    expect(onCopy).toHaveBeenCalledTimes(1);
    expect(onClear).toHaveBeenCalledTimes(1);
  });
});

describe("Settings row wrappers", () => {
  it("ToggleRow follows the switch state and reports a boolean", () => {
    const onChange = vi.fn();
    const props = {
      title: "Monitoring",
      onText: "On · watching",
      offText: "Off · idle",
      onChange,
    };
    const { rerender } = render(<ToggleRow {...props} checked={false} />);
    const toggle = screen.getByRole("checkbox", { name: "Monitoring" });
    expect(screen.getByText("Off · idle")).toBeInTheDocument();
    fireEvent.click(toggle);
    expect(onChange).toHaveBeenCalledWith(true);

    rerender(<ToggleRow {...props} checked />);
    expect(screen.getByText("On · watching")).toBeInTheDocument();
  });

  it("NumberRow scales milliseconds into seconds and back", () => {
    const onChange = vi.fn();
    render(
      <NumberRow
        title="Refresh interval"
        description="Seconds between scans"
        label="Refresh interval"
        unit="s"
        scale={1000}
        value={2000}
        min={0.5}
        max={60}
        step={0.5}
        onChange={onChange}
      />,
    );
    const input = screen.getByRole("spinbutton", { name: "Refresh interval" });
    expect(input).toHaveValue(2);
    fireEvent.change(input, { target: { value: "3.5" } });
    expect(onChange).toHaveBeenCalledWith(3500);
  });

  it("StepperRow names its stepper after the row", () => {
    render(<StepperRow title="Eye rest" value={10} min={1} max={300} unit="s" onChange={() => {}} />);
    expect(screen.getByRole("group", { name: "Eye rest" })).toBeInTheDocument();
  });

  it("SegmentedNumberRow reveals a custom field outside the presets", () => {
    const onChange = vi.fn();
    const props = {
      title: "Cooldown",
      presets: [1, 4],
      formatLabel: (value: number) => `${value} h`,
      customLabel: "Custom cooldown",
      customUnit: "h",
      customMin: 1,
      customMax: 720,
      onChange,
    };
    const { rerender } = render(<SegmentedNumberRow {...props} value={4} />);
    expect(screen.getByRole("button", { name: "4 h" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.queryByRole("spinbutton", { name: "Custom cooldown" })).toBeNull();

    rerender(<SegmentedNumberRow {...props} value={5} />);
    fireEvent.change(screen.getByRole("spinbutton", { name: "Custom cooldown" }), {
      target: { value: "6" },
    });
    expect(onChange).toHaveBeenCalledWith(6);
  });
});

describe("Cleanup view primitives", () => {
  it("LineRow keeps a label and value on one hairline row", () => {
    render(<LineRow label="Worktree" value="1.2 GB" active title="scanned" />);
    const row = screen.getByTitle("scanned");
    expect(row).toHaveClass("ui-line", "is-active");
    expect(row).toHaveTextContent("Worktree");
    expect(row).toHaveTextContent("1.2 GB");
  });

  it("ConfirmShell renders a back link above its body", () => {
    const onBack = vi.fn();
    render(
      <ConfirmShell backTo="targets" onBack={onBack} busy={false}>
        Confirm?
      </ConfirmShell>,
    );
    fireEvent.click(screen.getByRole("button", { name: "← Back to targets" }));
    expect(onBack).toHaveBeenCalledTimes(1);
    expect(screen.getByText("Confirm?")).toBeInTheDocument();
  });

  it("ReclaimValue can group the count", () => {
    const { container, rerender } = render(<ReclaimValue count={1234} bytes={2048} />);
    expect(container.textContent).toContain("1234 ·");
    rerender(<ReclaimValue count={1234} bytes={2048} locale />);
    expect(container.textContent).toContain("1,234 ·");
  });
});
