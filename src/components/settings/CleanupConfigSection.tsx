import { FiActivity, FiClock, FiEye, FiLayers, FiShield, FiSliders } from "react-icons/fi";
import {
  AUTO_PROFILES,
  CATEGORY_LABELS,
  COOLDOWN_HOURS,
  DEBOUNCE_TICKS,
  OS_HINTS,
} from "../../constants/settings";
import type { SettingsDraft } from "../../hooks/useSettingsDraft";
import type { UiEnvironment } from "../../types";
import {
  CategoryMatrix,
  type CategoryMatrixRow,
  CheckChip,
  Field,
  NumberRow,
  Panel,
  PresetGroup,
  RangeField,
  SegmentedField,
  SegmentedNumberRow,
  SettingGroup,
  StepperRow,
  TextArea,
  TimeField,
  ToggleRow,
} from "../ui";
import { PolicyFieldset } from "./PolicyFieldset";
import {
  CACHE_IDS,
  CACHE_SWITCHES,
  IDE_IDS,
  IDE_SWITCHES,
  allEnabled,
  debounceLabel,
  describeProfile,
} from "./shared";

export function CleanupConfigSection({
  cleanup,
  auto,
  autoProfile,
  rootsText,
  exclusionsText,
  patch,
  patchAuto,
  setRootsText,
  setExclusionsText,
  selectProfile,
  environment,
}: SettingsDraft & { environment: UiEnvironment | null }) {
const setCategory = (id: string, checked: boolean) =>
  patch({ enabled: { ...cleanup.enabled, [id]: checked } });

// The sweeper keeps fine-grained per-tool switches; the matrix rolls them up
// to a category so both modes can be compared on one line.
const matrixRows: CategoryMatrixRow[] = [
  {
    id: "cache",
    label: CATEGORY_LABELS.cache,
    hintText: "Download caches kept by npm, pnpm, Yarn, bun, uv, pip, Homebrew and other tools. They are fully reproducible, but removing one makes the next install slower.",
    manual: allEnabled(CACHE_IDS, cleanup.enabled),
    auto: auto.allowed_categories.cache !== false,
  },
  {
    id: "artifact",
    label: CATEGORY_LABELS.artifact,
    hintText: "Generated directories such as node_modules and target that a build can recreate. Old, untouched ones are offered in a manual sweep; an automatic pass may only remove what you allow here.",
    manual: "always",
    auto: auto.allowed_categories.artifact !== false,
  },
  {
    id: "python",
    label: CATEGORY_LABELS.python,
    hintText: "Virtualenvs and Python caches that can be rebuilt from the project's dependency files. Age filters decide when they are old enough to be offered.",
    manual: "always",
    auto: auto.allowed_categories.python !== false,
  },
  {
    id: "ide-cache",
    label: CATEGORY_LABELS["ide-cache"],
    hintText: "Editor and IDE scratch data, currently Xcode DerivedData. Safe to regenerate, though the next build of that project will take longer.",
    manual: allEnabled(IDE_IDS, cleanup.enabled),
    auto: auto.allowed_categories["ide-cache"] !== false,
  },
  {
    id: "git:maintenance",
    label: "Git maintenance",
    note: "high risk",
    hintText: "Git housekeeping such as pruning unreachable objects. It can be run in a manual sweep, but unattended cleanup never runs it because a bad ref could lose data.",
    manual: cleanup.enabled["git:maintenance"] !== false,
    auto: "blocked",
  },
  {
    id: "git:worktrees",
    label: "Git worktrees",
    note: "high risk",
    hintText: "Linked working trees belonging to a repository. They may hold real work, so automatic cleanup always blocks them; manual removal uses git's own worktree command.",
    manual: cleanup.enabled["git:worktrees"] !== false,
    auto: "blocked",
  },
];

const changeCategory = (id: string, mode: "manual" | "auto", checked: boolean) => {
  if (mode === "auto") {
    patchAuto({ allowed_categories: { ...auto.allowed_categories, [id]: checked } });
    return;
  }
  const ids = id === "cache" ? CACHE_IDS : id === "ide-cache" ? IDE_IDS : null;
  if (!ids) {
    setCategory(id, checked);
    return;
  }
  const enabled = { ...cleanup.enabled };
  ids.forEach((entry) => {
    enabled[entry] = checked;
  });
  patch({ enabled });
};  return (
      <Panel>
        <SettingGroup
          title="Scope & safety"
          hint="Applies to both manual sweeps and automatic passes."
          hintText="These boundaries apply to both the manual sweeper and the unattended low-storage passes. Nothing outside them is ever considered for removal."
          Icon={FiShield}
        >
          <Field
            label="Project roots"
            hint="one path per line — nothing outside these is touched"
            hintText="Only folders listed here are scanned for reproducible build artifacts and caches. Enter one absolute path per line; project data outside these roots is never swept."
          >
            <TextArea
              rows={3}
              value={rootsText}
              placeholder={OS_HINTS[environment?.os ?? "macos"].rootPlaceholder}
              onChange={(event) => setRootsText(event.target.value)}
            />
          </Field>

          <Field
            label="Exclusions"
            hint={OS_HINTS[environment?.os ?? "macos"].exclusionHint}
            hintText="Substrings that disqualify a path from cleanup — for example a project that must keep its build output. One substring per line; a match anywhere in the path is enough."
          >
            <TextArea
              rows={2}
              value={exclusionsText}
              onChange={(event) => setExclusionsText(event.target.value)}
            />
          </Field>

          <ToggleRow
            title="Dry-run mode"
            description="Preview only; real cleanup is disabled while this is on"
            hintText="Cleanup is simulated: Devvisor reports what it would remove but deletes nothing. Automatic passes are simulated too, so this is a safe way to check a new policy."
            Icon={FiEye}
            checked={cleanup.dry_run}
            onChange={(checked) => patch({ dry_run: checked })}
          />
          {cleanup.dry_run && (
            <p className="ui-warning">Dry-run is on — automatic passes are simulated too.</p>
          )}
        </SettingGroup>

        <SettingGroup
          title="What may be removed"
          hint="One list, two modes."
          hintText="The matrix compares what a manual sweep may remove with what unattended cleanup may remove. High-risk categories are blocked for automatic passes even when you allow them manually."
          Icon={FiLayers}
        >
          <CategoryMatrix rows={matrixRows} onChange={changeCategory} />
          <details className="ui-disclosure">
            <summary>Individual tool caches</summary>
            <h3 className="ui-subhead ui-subhead--first">{CATEGORY_LABELS.cache}</h3>
            <div className="ui-chip-group">
              {CACHE_SWITCHES.map((item) => (
                <CheckChip
                  key={item.id}
                  label={item.label}
                  checked={cleanup.enabled[item.id] !== false}
                  onChange={(checked) => setCategory(item.id, checked)}
                />
              ))}
            </div>

            <h3 className="ui-subhead">{CATEGORY_LABELS["ide-cache"]}</h3>
            <div className="ui-chip-group">
              {IDE_SWITCHES.map((item) => (
                <CheckChip
                  key={item.id}
                  label={item.label}
                  checked={cleanup.enabled[item.id] !== false}
                  onChange={(checked) => setCategory(item.id, checked)}
                />
              ))}
            </div>
          </details>
        </SettingGroup>

        <SettingGroup
          title="Manual sweep"
          hint="How old data must be before it is offered."
          hintText="A manual sweep only offers artifacts that have stayed untouched long enough. Age is measured from the artifact's last modification, not from when the project was last opened."
          Icon={FiClock}
        >
          <NumberRow
            title="Build output"
            description="Days a project's build output must stay untouched"
            hintText="Days a project's build directory must remain untouched before it is offered for cleanup. Recently built projects are left alone; lower values reclaim more but can catch work in progress."
            label="Idle days"
            unit="d"
            min={1}
            value={cleanup.idle_days}
            onChange={(value) => patch({ idle_days: value })}
          />
          <NumberRow
            title="Python environments"
            description="Days a venv or Python cache must stay untouched"
            hintText="Days a virtualenv or Python cache must remain untouched before it is offered. Builds and dependency installs refresh these timestamps, so active projects are skipped."
            label="Python idle days"
            unit="d"
            min={1}
            value={cleanup.python_idle_days}
            onChange={(value) => patch({ python_idle_days: value })}
          />
        </SettingGroup>

        <ToggleRow
          title="Automatic cleanup"
          onText="On · low-storage cleanup passes are allowed"
          offText="Off · no background cleanup passes"
          hintText="One switch for the background cleanup worker. When free storage stays low it removes only reproducible artifacts and records every deletion in an audit manifest. Worktrees are never auto-removed, and dry-run still simulates passes while it is on."
          Icon={FiActivity}
          label="Enable automatic cleanup"
          checked={auto.enabled}
          onChange={(checked) => patchAuto({ enabled: checked })}
        />

        <SettingGroup
          title="Automatic sweeper"
          hint={auto.enabled ? "Low-storage policy." : "Off — turn on to edit the policy."}
          hintText="The policy below applies only while Automatic cleanup is on: when free storage stays low, the worker removes only reproducible artifacts and records every deletion in an audit manifest. Worktrees are never auto-removed, and dry-run disables real passes."
          Icon={FiActivity}
        >
          <PolicyFieldset label="Auto cleanup policy" disabled={!auto.enabled}>
            <ToggleRow
              title="Notify when a pass finishes"
              description="native notification with bytes freed"
              hintText="Sends a desktop notification after each automatic pass with the bytes it freed. It stays on this machine; nothing is sent anywhere else."
              checked={auto.notify_on_complete}
              onChange={(checked) => patchAuto({ notify_on_complete: checked })}
            />

            <SettingGroup
              title="Schedule"
              hint={
                auto.schedule_mode === "off"
                  ? "Runs only when storage stays low."
                  : `${auto.schedule_mode} at ${String(auto.schedule_hour).padStart(2, "0")}:00 local time`
              }
              hintText="A schedule adds a wall-clock slot on top of the low-storage trigger. It still refuses to run while dry-run is on, during cooldown, while another pass is running or when Monitoring is off."
              Icon={FiClock}
            >
              <SegmentedField
                label="Automatic pass"
                hint="Off follows storage only."
                hintText="Daily and weekly passes run at the chosen local hour even when free storage is high; every target is still revalidated before it is removed."
                controlLabel="Auto cleanup schedule"
                value={(auto.schedule_mode === "daily" || auto.schedule_mode === "weekly"
                  ? auto.schedule_mode
                  : "off") as "off" | "daily" | "weekly"}
                options={[
                  { value: "off", label: "Off", title: "Trigger on low storage only" },
                  { value: "daily", label: "Daily", title: "Run once a day at the chosen hour" },
                  { value: "weekly", label: "Weekly", title: "Run once a week at the chosen hour" },
                ]}
                onChange={(mode) => patchAuto({ schedule_mode: mode })}
              />
              {auto.schedule_mode !== "off" && (
                <TimeField
                  label="Run at"
                  hint="Local time; minutes are ignored."
                  hintText="The app converts this hour to your local timezone. Scheduled passes still respect the cooldown and all cleanup safety gates."
                  value={auto.schedule_hour * 60}
                  onChange={(minutes) => patchAuto({ schedule_hour: Math.floor(minutes / 60) })}
                />
              )}
            </SettingGroup>

            <PresetGroup
              title="Profile"
              hint="One choice sets the whole policy."
              hintText="Profiles bundle the numbers that belong together: trigger, confirmation time, per-pass cap, cooldown and recent-file guard. Switches and category permissions stay under your direct control."
              Icon={FiSliders}
              controlLabel="Auto cleanup profile"
              pickerHintText="Gentle waits longer and reclaims less; Aggressive acts sooner and more often. Custom reveals each number for hand-tuning — the active profile is derived from the saved values, not stored separately."
              description={describeProfile(auto)}
              value={autoProfile}
              options={AUTO_PROFILES}
              onChange={selectProfile}
            />

            {autoProfile === "custom" && (
              <>
                <SettingGroup
                  title="Trigger"
                  hintText="Decides when a pass is allowed to start. Both the free-space threshold and the number of consecutive low readings must be met before anything is removed."
                  Icon={FiActivity}
                >
                  <RangeField
                    label="Free storage below"
                    hint="Pass starts at or under this"
                    hintText="A pass starts when free space is at or under this threshold. Below it, the worker only acts on the categories you have allowed."
                    unit="GB"
                    min={0.25}
                    max={100}
                    step={0.25}
                    sliderMin={0.25}
                    sliderMax={10}
                    value={auto.threshold_gb}
                    onChange={(value) => patchAuto({ threshold_gb: value })}
                    preview={
                      <span className="ui-muted">
                        A pass starts at {auto.threshold_gb} GB free or less · scheduled slots are
                        configured above
                      </span>
                    }
                  />
                  <SegmentedNumberRow
                    title="Confirm low storage for"
                    description="Consecutive low-storage checks"
                    hintText="Number of consecutive checks that must all report low space before a pass starts. This debounce stops a one-off spike in disk use from triggering cleanup."
                    value={auto.low_ticks_required}
                    presets={DEBOUNCE_TICKS}
                    formatLabel={debounceLabel}
                    customLabel="Custom consecutive checks"
                    customUnit="×"
                    customMin={1}
                    customMax={60}
                    onChange={(value) => patchAuto({ low_ticks_required: value })}
                  />
                </SettingGroup>

                <SettingGroup
                  title="Limits"
                  hintText="Caps on what a single automatic pass may do, so cleanup stays bounded even when storage is very low."
                  Icon={FiShield}
                >
                  <NumberRow
                    title="Reclaim per pass"
                    description="Maximum deleted in one run"
                    hintText="Maximum bytes a single pass may delete. It stops once this cap is reached and resumes on a later pass if storage is still low."
                    label="Max reclaim per pass"
                    unit="GB"
                    min={0.1}
                    max={500}
                    step={0.5}
                    value={auto.reclaim_target_gb}
                    onChange={(value) => patchAuto({ reclaim_target_gb: value })}
                  />
                  <SegmentedNumberRow
                    title="Cooldown between passes"
                    description="Minimum rest after a pass"
                    hintText="Minimum rest after a pass before another may start, so sweeps never run back-to-back. A longer cooldown is gentler on a busy machine."
                    value={auto.cooldown_hours}
                    presets={COOLDOWN_HOURS}
                    formatLabel={(hours) => `${hours} h`}
                    customLabel="Custom cooldown"
                    customUnit="h"
                    customMin={1}
                    customMax={720}
                    onChange={(value) => patchAuto({ cooldown_hours: value })}
                  />
                  <StepperRow
                    title="Skip files changed within"
                    description="Leave recently touched artifacts"
                    hintText="Artifacts modified more recently than this are left alone even when otherwise eligible. Raising it protects active work but reclaims less space."
                    label="Recent-file guard"
                    value={auto.recent_mtime_guard_minutes}
                    min={0}
                    max={1440}
                    step={5}
                    unit="min"
                    onChange={(value) => patchAuto({ recent_mtime_guard_minutes: value })}
                  />
                </SettingGroup>
              </>
            )}
          </PolicyFieldset>
        </SettingGroup>
      </Panel>
  );
}
