import { describe, expect, it } from "vitest";
import { item } from "../test/fixtures";
import { dependencyEdges, portTitles, relatedTitles } from "./relations";

describe("relations", () => {
  const db = item({
    id: "container:db",
    title: "db",
    fields: [{ label: "Port", value: "127.0.0.1:5432", kind: "port" }],
  });
  const web = item({
    id: "server:web",
    title: "Web",
    fields: [{ label: "URL", value: "127.0.0.1:3000", kind: "port" }],
    relations: {
      group: null,
      group_label: null,
      ports: [],
      links: [db.id],
      dependencies: [{ port: 5432, label: "Postgres" }],
    },
  });

  it("resolves exposed ports to service names", () => {
    const titles = portTitles([db, web]);
    expect(titles.get(5432)).toBe("db");
    expect(titles.get(3000)).toBe("Web");
  });

  it("labels dependency edges only when the port is known", () => {
    expect(dependencyEdges(web, portTitles([db, web]))).toEqual(["Postgres → db"]);
    expect(dependencyEdges(web, new Map())).toEqual([]);
  });

  it("resolves linked item ids to titles", () => {
    expect(relatedTitles(web, new Map([[db.id, db.title]]))).toEqual(["db"]);
  });
});
