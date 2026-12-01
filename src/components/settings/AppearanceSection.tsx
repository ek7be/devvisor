import { FiMonitor } from "react-icons/fi";
import { PRESET_NAMES, UI_MODE_OPTIONS, UI_PRESET_OPTIONS } from "../../constants/settings";
import type { SettingsDraft } from "../../hooks/useSettingsDraft";
import type { ResolvedTheme } from "../../theme";
import type { ThemeMode, UiEnvironment, UiPreset } from "../../types";
import { Panel, SegmentedField, SettingGroup, StatusStrip } from "../ui";

export function AppearanceSection({
  ui,
  patchUi,
  environment,
  allowPresetOverride,
  resolved,
}: SettingsDraft & {
  environment: UiEnvironment | null;
  allowPresetOverride: boolean;
  resolved: ResolvedTheme;
}) {
  return (
      <Panel>
        <SettingGroup
          title="Style"
          hint={
            allowPresetOverride
              ? "Auto uses the OS Devvisor was built for."
              : "Picked automatically from your platform."
          }
          hintText="Devvisor follows one of three platform-inspired looks. Each preset changes colors, type and corner radii together; brightness is independent. Changes preview immediately and save automatically."
          Icon={FiMonitor}
        >
          {allowPresetOverride && (
            <SegmentedField<UiPreset>
              label="Visual preset"
              hintText="Auto follows the OS Devvisor was built for; the other choices force a specific look on any OS. This picker is available in development builds so each theme can be checked everywhere."
              hint={
                ui.preset === "auto"
                  ? `Following this computer's OS (${environment?.os ?? "unknown"}).`
                  : `Using ${PRESET_NAMES[ui.preset]} on any OS.`
              }
              value={ui.preset}
              options={UI_PRESET_OPTIONS}
              onChange={(preset) => patchUi({ preset })}
            />
          )}

          <SegmentedField<ThemeMode>
            label="Brightness"
            hintText="System follows your OS light/dark setting as it changes. Light and Dark force one mode regardless of what the OS reports."
            hint="System follows the OS light/dark setting automatically."
            value={ui.mode}
            options={UI_MODE_OPTIONS}
            onChange={(mode) => patchUi({ mode })}
          />
        </SettingGroup>

        <StatusStrip
          tone="info"
          label={resolved.preset}
          title={`${PRESET_NAMES[resolved.preset]} · ${resolved.mode}`}
          detail={`Detected: ${environment?.os ?? "unknown"} / ${environment?.theme ?? "system"}. Changes are saved automatically.`}
        />
      </Panel>
  );
}
