import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { DetachedDetail } from "./DetachedDetail";
import { item } from "../test/fixtures";

describe("DetachedDetail", () => {
  it("shows the relation details that used to live only in an expanded row", () => {
    render(
      <DetachedDetail
        item={item({
          fields: [{ label: "Project", value: "/apps/my-next-app", kind: "text" }],
          relations: {
            group: null,
            group_label: null,
            ports: [],
            links: ["container:db"],
            dependencies: [{ port: 5432, label: "Postgres" }],
          },
          child_pids: [5100],
        })}
        output={null}
        history={[]}
        projects={{
          "/apps/my-next-app": { pinned: false, label: "", color: "", note: "Local dev" },
        }}
        related={["db"]}
        dependencyEdges={["Postgres → db"]}
        activity={[]}
        onAction={vi.fn()}
      />,
    );

    expect(screen.getByText("Linked to")).toBeTruthy();
    expect(screen.getByText("db")).toBeTruthy();
    expect(screen.getByText("Depends on")).toBeTruthy();
    expect(screen.getByText("Postgres")).toBeTruthy();
    expect(screen.getByText("Stack edges")).toBeTruthy();
    expect(screen.getByText("Postgres → db")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Copy child PID 5100" })).toBeTruthy();
    expect(screen.getByText("Note")).toBeTruthy();
    expect(screen.getByText("Local dev")).toBeTruthy();
  });

  it("asks for a selection when no item is selected", () => {
    render(
      <DetachedDetail
        item={null}
        output={null}
        history={[]}
        projects={{}}
        activity={[]}
        onAction={vi.fn()}
      />,
    );
    expect(screen.getByText("Select a row to see its details here.")).toBeTruthy();
  });
});
