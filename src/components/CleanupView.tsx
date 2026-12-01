import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { FiAlertTriangle } from "react-icons/fi";
import { describeAutoState } from "../autoCleanup";
import { CATEGORY_LABELS } from "../constants/settings";
import { formatBytes } from "../format";
import type {
  ActionResult,
  AutoCleanupConfig,
  AutoCleanupReport,
  AutoCleanupStatus,
  CleanupConfig,
  CleanupPlan,
  CleanupProgress,
  ManualCleanupReport,
  ProjectScan,
  StorageSnapshot,
} from "../types";
import { describeCleanupAction, isExcludedPath } from "../utils/cleanup";
import { ExportMenu } from "./ExportMenu";
import {
  Button,
  Checkbox,
  ConfirmShell,
  Empty,
  IconButton,
  LineRow,
  List,
  Panel,
  PlanStatus,
  ProgressBar,
  ReclaimValue,
  StackedBar,
  StatusStrip,
  StorageGauge,
  SummaryRow,
  stackedShade,
} from "./ui";

interface Props {
  /** Section selected in the strip below the main nav. */
  activeSection: string;
  plan: CleanupPlan | null;
  scan: ProjectScan | null;
  config: CleanupConfig | null;
  busy: boolean;
  sweep: CleanupProgress | null;
  lastSweep: ActionResult | null;
  refreshing: boolean;
  scanProgress: CleanupProgress | null;
  refreshedAt: number;
  snapshot: StorageSnapshot | null;
  autoStatus: AutoCleanupStatus | null;
  /** Saved policy, used only for the informational armed/blocked readout. */
  autoConfig: AutoCleanupConfig | null;
  autoHistory: AutoCleanupReport[];
  autoBusy: boolean;
  manualHistory: ManualCleanupReport[];
  onRefresh: () => void;
  onExecute: (ids: string[], dryRun: boolean) => void;
  onOpenSettings: (section?: string) => void;
  onRunAuto: () => void;
  onScanProjects: () => void;
  onRevealPath: (path: string) => void;
  onUndo: (reportId: string, entryId: string) => void;
  /** Engine cleanup panel, hosted here so both halves live on one page. */
  children?: ReactNode;
  /** Optional export controls; App supplies cached data and the formatter. */
  onExport?: (format: "json" | "csv" | "markdown") => void;
  onCopySummary?: () => void;
}

function clock(unix: number | null | undefined): string {
  return unix && unix > 0 ? new Date(unix * 1000).toLocaleTimeString() : "unknown";
}

function idleLabel(days: number): string {
  return days === Number.MAX_SAFE_INTEGER || days > 36500 ? "idle unknown" : `idle ${days}d`;
}

export function CleanupView({
  activeSection,
  plan,
  scan,
  config,
  busy,
  sweep,
  lastSweep,
  refreshing,
  scanProgress,
  refreshedAt,
  snapshot,
  autoStatus,
  autoConfig,
  autoHistory,
  autoBusy,
  manualHistory,
  onRefresh,
  onExecute,
  onOpenSettings,
  onRunAuto,
  onScanProjects,
  onRevealPath,
  onUndo,
  children,
  onExport,
  onCopySummary,
}: Props) {
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [confirming, setConfirming] = useState(false);
  const [selectedProject, setSelectedProject] = useState<string | null>(null);
  const [hoveredProject, setHoveredProject] = useState<string | null>(null);
  const activeProject = hoveredProject ?? selectedProject;

  // A fresh plan invalidates the previous selection.
  useEffect(() => {
    setSelected(new Set());
    setConfirming(false);
  }, [plan]);

  const targets = useMemo(() => plan?.targets ?? [], [plan]);
  const categories = useMemo(
    () => (plan?.categories ?? []).filter((category) => category.source === "cleanup"),
    [plan],
  );
  const enabled = useMemo(() => targets.filter((target) => target.enabled), [targets]);
  const safe = useMemo(() => enabled.filter((target) => target.risk !== "high"), [enabled]);
  const chosen = useMemo(
    () => targets.filter((target) => selected.has(target.id)),
    [targets, selected],
  );
  const chosenTotal = chosen.reduce((sum, target) => sum + target.size_bytes, 0);

  const toggle = (id: string) => {
    setSelected((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const selectSafe = () => setSelected(new Set(safe.map((target) => target.id)));
  const storageCategories = snapshot?.categories ?? [];
  const eligibleProjects = useMemo(
    () => (snapshot?.projects ?? []).filter((project) => project.eligible_bytes > 0),
    [snapshot],
  );
  const protectedProjects = useMemo(
    () => (scan?.projects ?? []).filter((project) => project.excluded),
    [scan],
  );
  const exclusionPatterns = config?.exclusions ?? [];
  const excludedTargets = useMemo(
    () => targets.filter((target) => isExcludedPath(target.path, exclusionPatterns)),
    [targets, exclusionPatterns],
  );

  // Informational only: the saved policy plus live worker state explain what
  // would happen right now. Editing the policy stays a Settings concern.
  const autoState = describeAutoState(
    autoConfig,
    autoStatus,
    config?.dry_run ?? false,
    snapshot?.disk_free_bytes ?? null,
  );
  const scheduleNote =
    autoConfig?.schedule_mode && autoConfig.schedule_mode !== "off"
      ? `${autoConfig.schedule_mode} at ${String(autoConfig.schedule_hour ?? 0).padStart(2, "0")}:00 · next ${clock(autoStatus?.next_scheduled_unix)}`
      : null;

  const clearSelection = useCallback(() => setSelected(new Set()), []);
  const previewChosen = useCallback(() => {
    onExecute(chosen.map((target) => target.id), true);
  }, [chosen, onExecute]);
  const startConfirm = useCallback(() => setConfirming(true), []);

  return (
    <>
      {activeSection === "disk-health" && (
        <Panel id="disk-health">
          {onExport && onCopySummary && (
            <ExportMenu onExport={onExport} onCopySummary={onCopySummary} />
          )}
          {snapshot === null ? (
            <Empty>Loading storage snapshot…</Empty>
          ) : (
            <>
              <LineRow
                title={[
                  snapshot.scan_at_unix > 0 ? `Scanned ${clock(snapshot.scan_at_unix)}` : null,
                  `Captured ${clock(snapshot.captured_at_unix)}`,
                  "Enabled, eligible targets plus safe container-engine data.",
                ]
                  .filter(Boolean)
                  .join(" · ")}
                label={
                  <>
                    Free <strong>{formatBytes(snapshot.disk_free_bytes)}</strong>
                  </>
                }
                value={
                  <>
                    <strong>{formatBytes(snapshot.reclaimable_bytes)}</strong> safe (incl. containers)
                  </>
                }
              />
              <StorageGauge
                thresholdGb={autoConfig?.threshold_gb ?? 1}
                freeGb={snapshot.disk_free_bytes / 1_000_000_000}
              />
              {snapshot.errors.length > 0 && (
                <p className="ui-note ui-note--warning">
                  Storage scan reported {snapshot.errors.length} problem
                  {snapshot.errors.length === 1 ? "" : "s"}: {snapshot.errors.join(" · ")}
                </p>
              )}
              {storageCategories.length > 0 && (
                <>
                  <StackedBar
                    segments={storageCategories.map((category) => ({
                      id: category.id,
                      label: `${category.label} (${category.risk}) — ${formatBytes(category.bytes)} · ${category.count} items`,
                      value: category.bytes,
                    }))}
                    label="Reclaimable by category"
                  />
                  <p className="ui-note">
                    {storageCategories
                      .map(
                        (category) =>
                          `${category.label} ${formatBytes(category.bytes)} · ${category.risk}`,
                      )
                      .join(" · ")}
                  </p>
                </>
              )}
            </>
          )}
          <h3 className="ui-subhead ui-subhead--first">Auto cleanup</h3>
          <StatusStrip
            tone={autoState.tone}
            label={autoState.label}
            title={autoState.title}
            detail={
              <>
                {autoState.detail}
                {scheduleNote && <> · {scheduleNote}</>}
                {autoStatus?.last_report && (
                  <> · last pass {formatBytes(autoStatus.last_report.freed_bytes)} freed</>
                )}
              </>
            }
          />
          <div className="ui-actions">
            <Button onClick={() => onOpenSettings("cleanup-config")}>Settings</Button>
            <Button variant="danger" onClick={onRunAuto} disabled={autoBusy || autoStatus?.running}>
              {autoBusy ? "Working…" : "Run now (safe targets)"}
            </Button>
          </div>
          <details className="ui-disclosure">
            <summary>Details</summary>
            {snapshot && snapshot.projects.length > 0 && (
              <>
                <h4 className="ui-subhead ui-subhead--first">Reclaimable by project</h4>
                <p className="ui-note">
                  Only idle, clean, non-excluded projects are eligible. Found bytes are shown for
                  comparison.
                </p>
                {eligibleProjects.length > 1 && (
                  <StackedBar
                    segments={eligibleProjects.map((project) => ({
                      id: project.root,
                      label: `${project.name} — ${formatBytes(project.eligible_bytes)} eligible · ${formatBytes(project.bytes)} found`,
                      value: project.eligible_bytes,
                    }))}
                    label="Share of eligible bytes by project"
                    activeId={activeProject}
                    onSelect={(id) =>
                      setSelectedProject((current) => (current === id ? null : id))
                    }
                  />
                )}
                {snapshot.projects.map((project) => {
                  const active = activeProject === project.root;
                  const shadeIndex = eligibleProjects.findIndex((entry) => entry.root === project.root);
                  return (
                    <LineRow
                      key={project.root}
                      active={active}
                      onMouseEnter={() => setHoveredProject(project.root)}
                      onMouseLeave={() => setHoveredProject(null)}
                      label={
                        <>
                          {shadeIndex >= 0 && (
                            <span
                              className="ui-stacked-swatch"
                              style={{
                                opacity: active ? 1 : stackedShade(shadeIndex, eligibleProjects.length),
                              }}
                              aria-hidden="true"
                            />
                          )}
                          {project.name}{" "}
                          <small>
                            {project.stack} · {formatBytes(project.bytes)} found · {idleLabel(project.idle_days)} ·{" "}
                            {project.worktree ? "worktree" : "branch"} · {project.artifacts} artifacts
                          </small>
                        </>
                      }
                      value={
                        <>
                          {formatBytes(project.eligible_bytes)} <small>eligible</small>
                        </>
                      }
                    />
                  );
                })}
              </>
            )}
            {(snapshot?.worktrees.length ?? 0) > 0 && (
              <>
                <h4 className="ui-subhead">Worktrees — review manually ({snapshot?.worktrees.length})</h4>
                {snapshot?.worktrees.map((worktree) => (
                  <LineRow
                    key={worktree.root}
                    label={worktree.name}
                    value={`${formatBytes(worktree.bytes)} · ${idleLabel(worktree.idle_days)} · ${worktree.artifacts} artifacts`}
                  />
                ))}
              </>
            )}
            <h4 className="ui-subhead">Auto run history ({autoHistory.length})</h4>
            {autoHistory.length === 0 ? (
              <Empty>No auto cleanup passes yet.</Empty>
            ) : (
              autoHistory
                .slice()
                .reverse()
                .map((report) => (
                  <div className="ui-run" key={report.id}>
                    <LineRow
                      label={`${new Date(report.finished_at_unix * 1000).toLocaleString()} · ${report.triggered_by}${report.dry_run ? " · simulated" : ""}`}
                      value={`${formatBytes(report.freed_bytes)} / ${formatBytes(report.estimated_bytes)}`}
                    />
                    <details className="ui-disclosure">
                      <summary>Audit manifest ({report.deleted.length})</summary>
                      {report.deleted.map((entry) => (
                        <div className="ui-artifact" key={`${report.id}-${entry.path}`}>
                          <span>{entry.label} · {entry.category}</span>
                          <span>{formatBytes(entry.size_bytes)}</span>
                        </div>
                      ))}
                    </details>
                  </div>
                ))
            )}
            <h4 className="ui-subhead">Manual runs ({manualHistory.length})</h4>
            {manualHistory.length === 0 ? (
              <Empty>No manual cleanup runs yet.</Empty>
            ) : (
              manualHistory
                .slice()
                .reverse()
                .map((run) => (
                  <div className="ui-run" key={run.id}>
                    <LineRow
                      label={`${new Date(run.finished_at_unix * 1000).toLocaleString()} · ${run.triggered_by}${run.dry_run ? " · simulated" : ""}`}
                      value={`${formatBytes(run.freed_bytes)} · ${run.target_count} targets`}
                    />
                    {run.failures.length > 0 && (
                      <p className="ui-note ui-note--warning">{run.failures.join(" · ")}</p>
                    )}
                    <details className="ui-disclosure">
                      <summary>Full manifest ({run.entries.length})</summary>
                      {run.entries.map((entry) => (
                        <div className="ui-artifact" key={entry.id}>
                          <span>
                            {entry.label} · {entry.category} · {entry.action_kind} · {entry.path}
                            {entry.restorable ? "" : " · not restorable"}
                          </span>
                          {entry.restorable && !run.dry_run ? (
                            <Button
                              size="sm"
                              onClick={() => onUndo(run.id, entry.id)}
                              disabled={busy}
                            >
                              Undo
                            </Button>
                          ) : null}
                        </div>
                      ))}
                    </details>
                  </div>
                ))
            )}
          </details>
        </Panel>
      )}

      {activeSection === "container-cleanup" && children}

      {activeSection === "dev-environment" && (
        <Panel>
          <PlanStatus refreshing={refreshing} refreshedAt={refreshedAt} scanProgress={scanProgress} />
          {onExport && onCopySummary && (
            <ExportMenu onExport={onExport} onCopySummary={onCopySummary} />
          )}

          {config?.dry_run && (
            <p className="ui-note ui-note--warning">
              Dry-run mode is on — previews never change anything.{" "}
              <Button variant="ghost" size="sm" onClick={() => onOpenSettings("cleanup-config")}>Change in Settings</Button>
            </p>
          )}
          {plan?.message && <p className="ui-note ui-note--warning">{plan.message}</p>}

          <List>
            <SummaryRow
              label="Available to reclaim"
              value={formatBytes(plan?.total_reclaimable_bytes ?? 0)}
              valueStrong
              title={`Including volumes: ${formatBytes(plan?.total_including_volumes_bytes ?? 0)}`}
              trailing={
                <>
                  <Button size="sm" onClick={selectSafe} disabled={safe.length === 0 || busy}>
                    Select safe
                  </Button>
                  <IconButton label="Refresh estimate" size="sm" onClick={onRefresh} disabled={busy}>
                    ↻
                  </IconButton>
                </>
              }
            />

            {categories.map((category) => (
              <SummaryRow
                key={category.id}
                title={category.reason ?? undefined}
                label={category.label}
                value={<ReclaimValue count={category.count} bytes={category.reclaimable_bytes} />}
                warning={
                  category.risk === "high" ? (
                    <FiAlertTriangle className="ui-icon-warning critical" aria-hidden="true" />
                  ) : undefined
                }
              />
            ))}
          </List>

          {targets.length === 0 && (
            <Empty>No cleanup targets yet. Add a project root in Settings, then refresh.</Empty>
          )}

          {targets.length > 0 && (
            <div className="ui-targets">
              {Object.entries(CATEGORY_LABELS).map(([group, label]) => {
                const groupTargets = targets.filter((target) => target.category === group);
                if (groupTargets.length === 0) return null;
                return (
                  <div className="ui-target-group" key={group}>
                    <h3 className="ui-subhead">{label}</h3>
                    {groupTargets.map((target) => (
                      <Checkbox
                        key={target.id}
                        className={`ui-target${target.enabled ? "" : " is-disabled"}`}
                        title={describeCleanupAction(target.action)}
                        checked={selected.has(target.id)}
                        disabled={!target.enabled || busy}
                        onChange={() => toggle(target.id)}
                        label={
                          <>
                            <span className="ui-target-name">
                              {target.label}
                              <small>{target.reason}</small>
                              <small>{target.path} · {target.source}</small>
                              <small>{describeCleanupAction(target.action)}</small>
                            </span>
                            <span className="ui-target-size">
                              {target.size_bytes > 0 ? formatBytes(target.size_bytes) : "—"}
                            </span>
                            {target.risk === "high" && (
                              <FiAlertTriangle className="ui-icon-warning critical" aria-hidden="true" />
                            )}
                          </>
                        }
                      />
                    ))}
                  </div>
                );
              })}
            </div>
          )}

          {targets.length > 0 && (
            <p className="ui-note">
              Cache sizes are estimates: prune commands remove only unreferenced
              packages, and store files hardlinked into projects can stay in use.
            </p>
          )}

          {chosen.length > 0 && !confirming && (
            <div className="ui-actions">
              <Button onClick={clearSelection} disabled={busy}>Clear</Button>
              <Button onClick={previewChosen} disabled={busy}>Preview</Button>
              <Button variant="danger" onClick={startConfirm} disabled={busy || config?.dry_run}>
                Clean up…
              </Button>
            </div>
          )}

          {confirming && (
            <ConfirmShell backTo="targets" onBack={() => setConfirming(false)} busy={busy}>
              <p className="ui-sheet-message">
                {chosen.length} targets, about {formatBytes(chosenTotal)}. Caches use their own
                prune command; project data is moved to Trash. Continue?
              </p>
              {chosen.some((target) => target.risk === "high") && (
                <p className="ui-sheet-message">This includes high-risk git worktree removal.</p>
              )}
              <div className="ui-actions">
                <Button onClick={() => setConfirming(false)} disabled={busy}>Cancel</Button>
                <Button
                  variant="danger"
                  onClick={() => {
                    onExecute(chosen.map((target) => target.id), false);
                    setConfirming(false);
                  }}
                  disabled={busy}
                >
                  {busy ? "Working…" : "Clean up"}
                </Button>
              </div>
            </ConfirmShell>
          )}

          {sweep && (
            <div className="ui-sweep-progress">
              <ProgressBar value={sweep.current} max={sweep.total} />
              <span>
                {sweep.current}/{sweep.total} · {sweep.label}
              </span>
            </div>
          )}

          {lastSweep && (
            <div className={`ui-result${lastSweep.ok ? " ui-result--success" : " ui-result--failed"}`}>
              <strong>{lastSweep.message}</strong>
              {Array.isArray(lastSweep.data?.failures) &&
                (lastSweep.data.failures as string[]).length > 0 && (
                  <details className="ui-disclosure">
                    <summary>{(lastSweep.data.failures as string[]).length} failures</summary>
                    <ul>
                      {(lastSweep.data.failures as string[]).map((failure) => (
                        <li key={failure}>{failure}</li>
                      ))}
                    </ul>
                  </details>
                )}
            </div>
          )}

          <details className="ui-disclosure">
            <summary>Project report ({scan?.projects.length ?? 0})</summary>
            <div className="ui-actions">
              <Button size="sm" onClick={onScanProjects} disabled={busy}>Scan now</Button>
            </div>
            {scan && scan.scanned_at_unix > 0 && (
              <p className="ui-note">Last scan {new Date(scan.scanned_at_unix * 1000).toLocaleString()}</p>
            )}
            {scan && scan.errors.length > 0 && (
              <p className="ui-note ui-note--warning">
                Scan reported {scan.errors.length} problem{scan.errors.length === 1 ? "" : "s"}:{" "}
                {scan.errors.join(" · ")}
              </p>
            )}
            {(scan?.projects.length ?? 0) === 0 ? (
              <Empty>No projects found under the configured roots.</Empty>
            ) : (
              scan?.projects.map((project) => (
                <div className="ui-run" key={project.root}>
                  <LineRow
                    label={project.name}
                    value={`${idleLabel(project.idle_days)} · ${project.git_clean ? "clean git" : "dirty git"} · ${project.branch ?? "no branch"}${project.worktree ? " · worktree" : ""}${project.excluded ? " · excluded" : ""}`}
                    title={project.root}
                  />
                  <p className="ui-note">{project.root} · last activity {clock(project.last_activity_unix)}</p>
                  {project.artifacts.map((artifact) => (
                    <div className="ui-artifact" key={artifact.path}>
                      <span>{artifact.kind}</span>
                      <span>{formatBytes(artifact.size_bytes)}</span>
                    </div>
                  ))}
                </div>
              ))
            )}
            <h4 className="ui-subhead">Protected projects ({protectedProjects.length})</h4>
            {protectedProjects.length === 0 ? (
              <Empty>No projects protected by .devvisor-keep.</Empty>
            ) : (
              protectedProjects.map((project) => (
                <div className="ui-artifact" key={project.root}>
                  <span>{project.name} · {project.root}</span>
                  <Button size="sm" variant="ghost" onClick={() => onRevealPath(project.root)}>
                    Reveal
                  </Button>
                </div>
              ))
            )}
            <p className="ui-note">
              {excludedTargets.length} path{excludedTargets.length === 1 ? "" : "s"} in this plan match
              the {exclusionPatterns.length} exclusion pattern{exclusionPatterns.length === 1 ? "" : "s"}.
            </p>
          </details>
        </Panel>
      )}
    </>
  );
}
