import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { DetachedLayout } from "./DetachedLayout";
import { detectSurface } from "../surface";

describe("wide surface", () => {
  it("selects the wide surface only for ?surface=detached", () => {
    expect(detectSurface("?surface=detached")).toBe("detached");
    expect(detectSurface("")).toBe("popover");
    expect(detectSurface("?surface=other")).toBe("popover");
  });

  it("renders the list and detail panes as labelled regions", () => {
    render(<DetachedLayout list={<p>list content</p>} detail={<p>detail content</p>} />);
    expect(document.querySelector('[data-surface="detached"]')).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Inventory list" })).toHaveTextContent("list content");
    expect(screen.getByRole("region", { name: "Details and activity" })).toHaveTextContent(
      "detail content",
    );
  });
});
