import type {
  AutoCleanupReport,
  CleanupPlan,
  Inventory,
  ProjectScan,
  Settings,
} from "../types";

export type ExportFormat = "json" | "csv" | "markdown";

/** Neutral values for sections that have not loaded yet. */
export const EMPTY_INVENTORY: Inventory = {
  servers: [],
  items: [],
  scanned_at: 0,
  counts: { servers: 0, containers: 0, attention: false },
  docker_available: false,
  docker_message: null,
  metrics_history: {},
};
export const EMPTY_CLEANUP_PLAN: CleanupPlan = {
  available: false,
  message: null,
  categories: [],
  options: { until: null, all_images: false, keep_storage: null },
  total_reclaimable_bytes: 0,
  total_including_volumes_bytes: 0,
  targets: [],
};
export const EMPTY_PROJECT_SCAN: ProjectScan = { scanned_at_unix: 0, projects: [], errors: [] };

export interface ExportData {
  generated_at: string;
  inventory: Inventory;
  cleanup_plan: CleanupPlan;
  project_scan: ProjectScan;
  auto_cleanup_history: AutoCleanupReport[];
  settings: Settings;
}

/** Everything is already cached in the UI; building an export never touches
 *  the filesystem or the network. */
export function buildExportData(input: Omit<ExportData, "generated_at">): ExportData {
  return { generated_at: new Date().toISOString(), ...input };
}

const cell = (value: unknown): string => {
  const text = value == null ? "" : String(value);
  return /[",\n]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text;
};

function rows(data: ExportData): string[][] {
  const rows: string[][] = [["kind", "id", "title", "project", "status", "bytes"]];
  for (const item of data.inventory.items) {
    rows.push([
      item.kind,
      item.id,
      item.title,
      item.subtitle,
      item.status,
      "",
    ]);
  }
  for (const target of data.cleanup_plan.targets) {
    rows.push([
      `cleanup:${target.category}`,
      target.id,
      target.label,
      target.project ?? "",
      target.enabled ? "enabled" : "disabled",
      String(target.size_bytes),
    ]);
  }
  for (const report of data.auto_cleanup_history) {
    rows.push([
      "auto-cleanup",
      report.id,
      report.triggered_by,
      "",
      report.failures.length ? "failed" : "ok",
      String(report.freed_bytes),
    ]);
  }
  return rows;
}

export function toCsv(data: ExportData): string {
  return rows(data).map((row) => row.map(cell).join(",")).join("\n") + "\n";
}

function markdownTable(header: string[], body: string[][]): string {
  return [
    `| ${header.join(" | ")} |`,
    `| ${header.map(() => "---").join(" | ")} |`,
    ...body.map((row) => `| ${row.join(" | ")} |`),
  ].join("\n");
}

export function toMarkdown(data: ExportData): string {
  const counts = data.inventory.counts;
  const items = data.inventory.items.map((item) => [
    item.title.replace(/\|/g, "\\|"),
    item.kind,
    item.status,
    item.subtitle.replace(/\|/g, "\\|"),
  ]);
  const targets = data.cleanup_plan.targets.slice(0, 50).map((target) => [
    target.label.replace(/\|/g, "\\|"),
    target.category,
    target.enabled ? "enabled" : "disabled",
    String(target.size_bytes),
  ]);
  const runs = data.auto_cleanup_history.slice(-20).map((report) => [
    report.id,
    new Date(report.started_at_unix * 1000).toISOString(),
    String(report.freed_bytes),
    String(report.failures.length),
  ]);
  return [
    "# Devvisor export",
    "",
    `Generated ${data.generated_at}`,
    "",
    `## Inventory`,
    "",
    `${counts.servers} servers · ${counts.containers} containers`,
    "",
    markdownTable(["Name", "Kind", "Status", "Project"], items),
    "",
    `## Cleanup plan`,
    "",
    markdownTable(["Target", "Category", "State", "Bytes"], targets),
    "",
    `## Audit history`,
    "",
    markdownTable(["Run", "Started", "Freed bytes", "Failures"], runs),
    "",
    `## Project scan`,
    "",
    markdownTable(
      ["Project", "Stack", "Idle days"],
      data.project_scan.projects.map((project) => [
        project.name.replace(/\|/g, "\\|"),
        project.root.replace(/\|/g, "\\|"),
        String(project.idle_days),
      ]),
    ),
    "",
  ].join("\n");
}

export function serialize(data: ExportData, format: ExportFormat): string {
  if (format === "csv") return toCsv(data);
  if (format === "markdown") return toMarkdown(data);
  return JSON.stringify(data, null, 2);
}

export function downloadExport(data: ExportData, format: ExportFormat): void {
  const contents = serialize(data, format);
  const blob = new Blob([contents], {
    type: format === "json" ? "application/json" : format === "csv" ? "text/csv" : "text/markdown",
  });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = `devvisor-${format}-${new Date().toISOString().slice(0, 10)}.${format}`;
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  URL.revokeObjectURL(url);
}

export async function copySummary(data: ExportData): Promise<void> {
  const summary = [
    `Devvisor · ${data.generated_at}`,
    `${data.inventory.counts.servers} servers · ${data.inventory.counts.containers} containers`,
    `Cleanup estimate: ${data.cleanup_plan.total_reclaimable_bytes} bytes`,
    `Audit runs: ${data.auto_cleanup_history.length}`,
  ].join("\n");
  await navigator.clipboard?.writeText(summary);
}
