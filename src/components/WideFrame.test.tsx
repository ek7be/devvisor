import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { WideFrame } from "./WideFrame";

const views = ["inventory", "activity", "cleanup", "settings"] as const;

describe("WideFrame", () => {
  it("shows the detail pane for Home in the wide surface", () => {
    render(
      <WideFrame surface="detached" view="inventory" list={<p>list</p>} detail={<p>detail</p>} />,
    );
    expect(screen.getByRole("region", { name: "Inventory list" })).toHaveTextContent("list");
    expect(screen.getByRole("region", { name: "Details and activity" })).toHaveTextContent("detail");
  });

  it.each(views.filter((view) => view !== "inventory"))(
    "hides the detail pane on %s in the wide surface",
    (view) => {
      render(
        <WideFrame surface="detached" view={view} list={<p>list</p>} detail={<p>detail</p>} />,
      );
      expect(screen.getByText("list")).toBeTruthy();
      expect(screen.queryByText("detail")).toBeNull();
      expect(document.querySelector(".ui-detached-layout")).toBeNull();
    },
  );

  it("never uses the two-column frame in the popover", () => {
    render(
      <WideFrame surface="popover" view="inventory" list={<p>list</p>} detail={<p>detail</p>} />,
    );
    expect(screen.getByText("list")).toBeTruthy();
    expect(screen.queryByText("detail")).toBeNull();
    expect(document.querySelector(".ui-detached-layout")).toBeNull();
  });
});
