import { useState } from "react";
import { FiAlertTriangle } from "react-icons/fi";
import { formatBytes } from "../format";
import { optionsToParams } from "../utils/cleanup";
import type {
  ActionResult,
  ActionSpec,
  CleanupCategory,
  CleanupOptions,
  CleanupPlan,
  ConfirmRequest,
  DiskUsage,
  Item,
  VolumeInfo,
} from "../types";
import { ConfirmContent } from "./ConfirmContent";
import {
  Button,
  ConfirmShell,
  Empty,
  IconButton,
  LineRow,
  List,
  Panel,
  PlanStatus,
  ReclaimValue,
  Select,
  SummaryRow,
} from "./ui";

interface Props {
  disk: DiskUsage | null;
  systems: Item[];
  busy: boolean;
  plan: CleanupPlan | null;
  planLoading: boolean;
  refreshedAt: number;
  options: CleanupOptions;
  volumes: VolumeInfo[];
  lastResult: ActionResult | null;
  onOptionsChange: (options: CleanupOptions) => void;
  onDownloadManifest: () => void;
  onRefreshPlan: () => void;
  onPrune: (
    item: Item,
    action: ActionSpec,
    includeVolumes: boolean,
    params: Record<string, string>,
  ) => void;
}

const OLDER_THAN = [
  { value: "24h", label: "24 hours" },
  { value: "168h", label: "7 days" },
  { value: "720h", label: "30 days" },
  { value: "all", label: "Anything" },
];
const IMAGES = [
  { value: "dangling", label: "Dangling only" },
  { value: "all", label: "All unused" },
];
const CACHE_BUDGET = [
  { value: "none", label: "No budget" },
  { value: "1gb", label: "1 GB" },
  { value: "5gb", label: "5 GB" },
];

export function DockerView({
  disk,
  systems,
  busy,
  plan,
  planLoading,
  refreshedAt,
  options,
  volumes,
  lastResult,
  onOptionsChange,
  onDownloadManifest,
  onRefreshPlan,
  onPrune,
}: Props) {
  const [confirm, setConfirm] = useState<ConfirmRequest | null>(null);

  // Each engine owns its own system item. Looking actions up by the category's
  // source keeps a Podman prune button from ever pruning Docker (and vice
  // versa) when both engines are running.
  const systemItems = systems.filter(
    (item) => item.kind === "system" && item.actions.some((action) => action.id === "prune"),
  );
  const itemFor = (source: string) =>
    systemItems.find((item) => item.source === source) ?? systemItems[0] ?? null;
  const engineName =
    systemItems.length > 1
      ? "Container"
      : systemItems[0]?.source === "podman"
        ? "Podman"
        : "Docker";
  const compositeActionsFor = (item: Item | null) =>
    item?.actions.filter((action) => action.id === "prune" || action.id === "prune-volumes") ?? [];

  // The engine plan is built with scope=docker, so the backend's plan totals
  // already are this page's subtotal. Reading them keeps the headline from
  // drifting away from what the Engine actually estimated.
  const safeTotal = plan?.total_reclaimable_bytes ?? 0;

  /** Reuse the engine's ActionSpec, but show the category's own wording. */
  const actionFor = (category: CleanupCategory, item: Item | null): ActionSpec | null => {
    if (!item) return null;
    const base = item.actions.find((action) => action.id === category.action_id);
    return {
      id: category.action_id,
      label: base?.label ?? `Prune ${category.label.toLowerCase()}…`,
      icon: base?.icon ?? null,
      destructive: category.destructive || (base?.destructive ?? false),
      needs_confirm: true,
      confirm_message: category.confirm_message ?? base?.confirm_message ?? "Are you sure?",
    };
  };

  /** Shown while an engine is unavailable or the on-demand estimate failed. */
  const renderDockerFallback = () => {
    const available = disk?.available;
    const item = systemItems[0] ?? null;
    const compositeActions = compositeActionsFor(item);
    return (
      <SummaryRow
        label={`${engineName} disk`}
        value={available ? <strong>{formatBytes(disk.reclaimable_bytes)}</strong> : "unavailable"}
        title={
          available
            ? `Reclaimable ${formatBytes(disk.reclaimable_bytes)} (unused images ${formatBytes(disk.images_unused_bytes)} · build cache ${formatBytes(disk.build_cache_reclaimable_bytes)}) · Images ${formatBytes(disk.images_bytes)} · Containers ${formatBytes(disk.containers_bytes)} · Volumes ${formatBytes(disk.volumes_bytes)}`
            : disk?.message ?? `${engineName} disk usage unavailable`
        }
        trailing={
          compositeActions.length > 0 ? (
            <span className="ui-row-trailing">
              {compositeActions.map((action) => (
                <Button
                  key={action.id}
                  size="sm"
                  title={action.label}
                  variant={action.id === "prune-volumes" ? "solid-danger" : "danger"}
                  onClick={() => item && setConfirm({ item, action })}
                  disabled={busy}
                >
                  {action.id === "prune-volumes" ? "Prune + volumes" : "Prune"}
                </Button>
              ))}
            </span>
          ) : undefined
        }
      />
    );
  };

  const renderPlan = () => {
    if (!plan?.available || systemItems.length === 0) return renderDockerFallback();
    return (
      <>
        <PlanStatus refreshing={planLoading} refreshedAt={refreshedAt} variant="stacked" />
        <div className="ui-mini-grid">
          <label className="ui-mini-field">
            <span>Older than</span>
            <Select
              options={OLDER_THAN}
              value={options.until ?? "all"}
              onChange={(event) =>
                onOptionsChange({ ...options, until: event.target.value === "all" ? null : event.target.value })
              }
            />
          </label>
          <label className="ui-mini-field">
            <span>Images</span>
            <Select
              options={IMAGES}
              value={options.all_images ? "all" : "dangling"}
              onChange={(event) => onOptionsChange({ ...options, all_images: event.target.value === "all" })}
            />
          </label>
          <label className="ui-mini-field">
            <span>Keep cache</span>
            <Select
              options={CACHE_BUDGET}
              value={options.keep_storage ?? "none"}
              onChange={(event) =>
                onOptionsChange({ ...options, keep_storage: event.target.value === "none" ? null : event.target.value })
              }
            />
          </label>
          <IconButton
            label="Refresh estimate"
            className="ui-mini-refresh"
            onClick={onRefreshPlan}
            disabled={planLoading || busy}
          >
            {planLoading ? "…" : "↻"}
          </IconButton>
        </div>

        {plan.message && <p className="ui-note ui-note--warning">{plan.message}</p>}

        <List>
          {plan.categories
            .filter((category) => category.source === "docker" || category.source === "podman")
            .map((category) => {
              const item = itemFor(category.source);
              const action = actionFor(category, item);
              return (
                <SummaryRow
                  key={category.id}
                  title={`${category.source}: ${category.detail ?? ""}`}
                  label={
                    <>
                      {category.label}
                      {systemItems.length > 1 && <span className="ui-muted"> · {category.source}</span>}
                      {category.destructive && (
                        <FiAlertTriangle className="ui-icon-warning critical" aria-hidden="true" />
                      )}
                    </>
                  }
                  value={
                    <ReclaimValue count={category.count} bytes={category.reclaimable_bytes} locale />
                  }
                  trailing={
                    action && item ? (
                      <Button
                        size="sm"
                        variant={category.destructive ? "solid-danger" : "default"}
                        onClick={() => setConfirm({ item, action })}
                        disabled={busy}
                      >
                        {category.destructive ? "Prune + volumes…" : "Prune…"}
                      </Button>
                    ) : undefined
                  }
                />
              );
            })}

          <SummaryRow
            className="ui-total-row"
            label="Safe cleanup total"
            value={formatBytes(safeTotal)}
            strongLabel
            valueStrong
            trailing={systemItems.flatMap((item) =>
              compositeActionsFor(item).map((action) => (
                <Button
                  key={`${item.id}:${action.id}`}
                  size="sm"
                  title={`${item.title} — ${action.label}`}
                  variant={action.id === "prune-volumes" ? "solid-danger" : "danger"}
                  onClick={() => setConfirm({ item, action })}
                  disabled={busy}
                >
                  {action.id === "prune-volumes" ? "Clean up + volumes…" : "Clean up…"}
                </Button>
              )),
            )}
          />
        </List>

        {typeof lastResult?.data?.reclaimed_bytes === "number" && (
          <p className="ui-result">
            Last cleanup freed about {formatBytes(lastResult.data.reclaimed_bytes)}.
          </p>
        )}

        <details className="ui-disclosure">
          <summary>Volumes ({volumes.length})</summary>
          <p className="ui-note">
            Volumes may hold real data and are excluded from the safe total
            ({formatBytes(plan?.total_including_volumes_bytes ?? 0)} including volumes).
            Keep one by adding its name to Cleanup exclusions in Settings.
          </p>
          <div className="ui-actions">
            <Button size="sm" onClick={onDownloadManifest} disabled={busy}>
              Download manifest
            </Button>
          </div>
          {volumes.length === 0 ? (
            <Empty>No volumes reported by this engine.</Empty>
          ) : (
            volumes.map((volume) => (
              <div className="ui-run" key={`${volume.name}-${volume.mountpoint}`}>
                <LineRow
                  label={volume.name}
                  value={formatBytes(volume.size_bytes)}
                  title={volume.mountpoint}
                />
                <p className="ui-note">
                  {volume.driver} · {volume.mountpoint} · created{" "}
                  {volume.created_at > 0
                    ? new Date(volume.created_at * 1000).toLocaleString()
                    : "unknown"}
                </p>
                <p className="ui-note">
                  {volume.used_by.length > 0
                    ? `Used by ${volume.used_by.join(", ")}`
                    : "Not attached to a container"}
                </p>
              </div>
            ))
          )}
        </details>
      </>
    );
  };

  const renderConfirm = () => (
    <ConfirmShell backTo="cleanup" onBack={() => setConfirm(null)} busy={busy}>
      {plan?.available && (
        <p className="ui-note">
          {(() => {
            const category = plan.categories.find((entry) => entry.action_id === confirm?.action.id);
            return category
              ? `Estimated for ${category.label.toLowerCase()}: ${formatBytes(category.reclaimable_bytes)}`
              : `Estimate with the current options: ${formatBytes(safeTotal)} reclaimable`;
          })()}
        </p>
      )}
      {confirm && (
        <ConfirmContent
          item={confirm.item}
          action={confirm.action}
          busy={busy}
          onCancel={() => setConfirm(null)}
          onConfirm={(includeVolumes) => {
            onPrune(confirm.item, confirm.action, includeVolumes, optionsToParams(options));
            setConfirm(null);
          }}
        />
      )}
    </ConfirmShell>
  );

  return (
    <Panel id="container-cleanup">
      {confirm ? renderConfirm() : renderPlan()}
    </Panel>
  );
}
