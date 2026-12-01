import { FiBell, FiPlay, FiShield } from "react-icons/fi";
import type { SettingsDraft } from "../../hooks/useSettingsDraft";
import type { CustomAction } from "../../types";
import {
  Button,
  Checkbox,
  Field,
  NumberField,
  SettingGroup,
  TextField,
  ToggleRow,
} from "../ui";

const blankAction = (index: number): CustomAction => ({
  id: `action-${index}`,
  label: `Custom action ${index}`,
  project_root: "",
  program: "node",
  args: [],
  needs_confirm: true,
});

/** Opt-in alerts, sustained thresholds and the data-only custom-action list.
 *  All controls autosave with the rest of General through `SettingsDraft`. */
export function MonitoringSection({
  monitoring,
  integrations,
  customActions,
  patchMonitoring,
  patchIntegrations,
  patchCustomActions,
}: SettingsDraft) {
  const patch = (index: number, changes: Partial<CustomAction>) =>
    patchCustomActions(customActions.map((action, at) => (at === index ? { ...action, ...changes } : action)));

  return (
    <>
      <SettingGroup
        title="Health alerts & thresholds"
        hint="All notifications are off until you opt in."
        hintText="Activity is always recorded locally. Notifications additionally appear as OS alerts, and only after a health change has been confirmed by two consecutive probes. CPU and memory thresholds are disabled while their value is empty."
        Icon={FiBell}
      >
        <ToggleRow
          title="Notify on health change"
          description="Desktop alert when a server becomes unhealthy or recovers"
          checked={monitoring.notify_on_health_change}
          onChange={(checked) => patchMonitoring({ notify_on_health_change: checked })}
          Icon={FiBell}
        />
        <Field
          label="Sustained threshold window"
          hint="seconds a breach must hold before it is recorded"
        >
          <NumberField
            label="Sustained seconds"
            aria-label="Sustained threshold window in seconds"
            min={5}
            max={3600}
            step={5}
            value={monitoring.sustained_seconds}
            unit="s"
            onChange={(event) => {
              const value = Number(event.target.value);
              if (Number.isFinite(value)) patchMonitoring({ sustained_seconds: value });
            }}
          />
        </Field>
        <Field label="CPU threshold">
          <div className="ui-actions ui-actions--start">
            <Checkbox
              id="cpu-threshold-enabled"
              label="Alert on sustained CPU"
              checked={monitoring.cpu_threshold_pct !== null}
              onChange={(event) =>
                patchMonitoring({ cpu_threshold_pct: event.target.checked ? 80 : null })
              }
            />
            {monitoring.cpu_threshold_pct !== null && (
              <NumberField
                label="CPU percent"
                aria-label="CPU threshold percent"
                min={1}
                max={100}
                value={monitoring.cpu_threshold_pct}
                unit="%"
                onChange={(event) => {
                  const value = Number(event.target.value);
                  patchMonitoring({
                    cpu_threshold_pct: Number.isFinite(value) ? value : null,
                  });
                }}
              />
            )}
          </div>
        </Field>
        <Field label="Memory threshold">
          <div className="ui-actions ui-actions--start">
            <Checkbox
              id="mem-threshold-enabled"
              label="Alert on sustained memory"
              checked={monitoring.mem_threshold_mb !== null}
              onChange={(event) =>
                patchMonitoring({ mem_threshold_mb: event.target.checked ? 512 : null })
              }
            />
            {monitoring.mem_threshold_mb !== null && (
              <NumberField
                label="Memory MB"
                aria-label="Memory threshold in megabytes"
                min={1}
                max={1_000_000}
                value={monitoring.mem_threshold_mb}
                unit="MB"
                onChange={(event) => {
                  const value = Number(event.target.value);
                  patchMonitoring({ mem_threshold_mb: Number.isFinite(value) ? value : null });
                }}
              />
            )}
          </div>
        </Field>
      </SettingGroup>

      <SettingGroup
        title="Custom actions"
        hint="Allowlisted, argv-only commands scoped to a project root."
        hintText="A custom action only appears on servers whose project root is inside the directory you enter. The program must be in the allowed runtimes list; no shell is used. Invalid entries are dropped when the settings are validated."
        Icon={FiPlay}
      >
        {customActions.length === 0 && (
          <p className="ui-note">No custom actions yet. Add one to see it on matching rows.</p>
        )}
        {customActions.map((action, index) => (
          <div className="ui-custom-action" key={action.id}>
            <Field label="Id">
              <TextField
                aria-label={`Custom action ${index + 1} id`}
                value={action.id}
                onChange={(event) => patch(index, { id: event.target.value })}
              />
            </Field>
            <Field label="Label">
              <TextField
                aria-label={`Custom action ${index + 1} label`}
                value={action.label}
                onChange={(event) => patch(index, { label: event.target.value })}
              />
            </Field>
            <Field label="Project root" hint="actions attach to servers under this directory">
              <TextField
                aria-label={`Custom action ${index + 1} project root`}
                value={action.project_root}
                onChange={(event) => patch(index, { project_root: event.target.value })}
              />
            </Field>
            <Field label="Program" hint="must be an allowed runtime">
              <TextField
                aria-label={`Custom action ${index + 1} program`}
                value={action.program}
                onChange={(event) => patch(index, { program: event.target.value })}
              />
            </Field>
            <Field label="Arguments" hint="one argument per line; no shell metacharacters">
              <TextField
                aria-label={`Custom action ${index + 1} arguments`}
                value={action.args.join("\n")}
                onChange={(event) =>
                  patch(index, {
                    args: event.target.value.split("\n").filter((line) => line.length > 0),
                  })
                }
              />
            </Field>
            <p className="ui-note">
              Command: {action.program} {action.args.join(" ")}
            </p>
            <Checkbox
              id={`custom-confirm-${index}`}
              label="Require confirmation"
              checked={action.needs_confirm}
              onChange={(event) => patch(index, { needs_confirm: event.target.checked })}
            />
            <Button
              variant="danger"
              size="sm"
              onClick={() => patchCustomActions(customActions.filter((_, at) => at !== index))}
            >
              Remove
            </Button>
          </div>
        ))}
        <Button onClick={() => patchCustomActions([...customActions, blankAction(customActions.length + 1)])}>
          Add custom action
        </Button>
      </SettingGroup>

      <SettingGroup
        title="Integrations"
        hint="Native engine capabilities."
        Icon={FiShield}
      >
        <ToggleRow
          title="Podman native pods"
          description="Show pods through Podman's libpod API when it responds"
          checked={integrations.podman_native}
          onChange={(checked) => patchIntegrations({ podman_native: checked })}
        />
      </SettingGroup>
    </>
  );
}
