import { FiEyeOff } from "react-icons/fi";
import type { SettingsDraft } from "../../hooks/useSettingsDraft";
import type { MenuBarApp, MenuBarStatus } from "../../types";
import { Button, Panel, SettingGroup, SettingRow, StatusStrip, ToggleRow } from "../ui";
import { PolicyFieldset } from "./PolicyFieldset";

export function MenuBarSection({
  menuBar,
  patchMenuBar,
  menuBarStatus,
  menuBarApps,
  onToggleMenuBar,
  onRefreshMenuBarApps,
}: SettingsDraft & {
  menuBarStatus: MenuBarStatus | null;
  menuBarApps: MenuBarApp[];
  onToggleMenuBar: (collapsed: boolean) => void;
  onRefreshMenuBarApps: () => void;
}) {
  const toggleHiddenBundle = (bundleId: string, hidden: boolean) => {
    const next = new Set(menuBar.hidden_bundles);
    if (hidden) next.add(bundleId);
    else next.delete(bundleId);
    patchMenuBar({ hidden_bundles: [...next].sort((a, b) => a.localeCompare(b)) });
  };
  return (
      <Panel>
        <ToggleRow
          title="Hide other menu bar icons"
          onText={`On · other apps' icons are hidden and stay hidden after restarting (${menuBarStatus?.mode === "native" ? "native macOS" : "separator"} engine)`}
          offText="Off · the menu bar is untouched"
          hintText="macOS only. Turning this on hides the icons of the apps below and keeps them hidden after restarting Devvisor; turning it off reveals them. If none are selected yet, the apps currently running are chosen for you and can be deselected one by one. Devvisor's own eye icon always stays, so you can bring them back. No Accessibility permission and no private data is involved."
          label="Enable menu bar hiding"
          checked={menuBar.enabled}
          onChange={(enabled) => {
            patchMenuBar({ enabled });
            onToggleMenuBar(enabled);
          }}
        />
        <PolicyFieldset label="Menu bar policy" disabled={!menuBar.enabled}>
          {menuBarStatus && (
            <StatusStrip
              tone={menuBarStatus.supported ? "info" : "warning"}
              label={menuBarStatus.mode}
              title={menuBarStatus.collapsed ? "Icons are hidden" : "All icons are visible"}
              detail={menuBarStatus.detail}
            />
          )}
          <SettingGroup
            title="Apps to hide"
            hint="Choose which apps lose their icon when collapsed."
            hintText="Hiding is per app: every icon that app owns is hidden together. macOS's own items — clock, Wi-Fi, Control Center — are never hidden. Apps you have not selected stay visible."
            Icon={FiEyeOff}
            action={
              <Button size="sm" onClick={onRefreshMenuBarApps}>
                Refresh
              </Button>
            }
          >
            {menuBarApps.length === 0 && (
              <small className="ui-field__hint">No running apps with a bundle identifier were found.</small>
            )}
            {menuBarApps.map((app) => (
              <ToggleRow
                key={app.bundle_id}
                title={app.name}
                description={app.bundle_id}
                label={`Hide ${app.name}`}
                checked={menuBar.hidden_bundles.includes(app.bundle_id)}
                onChange={(hidden) => toggleHiddenBundle(app.bundle_id, hidden)}
              />
            ))}
            {menuBar.hidden_bundles
              .filter((id) => !menuBarApps.some((app) => app.bundle_id === id))
              .map((id) => (
                <SettingRow
                  key={id}
                  title={id}
                  description="Saved selection · app is not running now"
                  control={
                    <Button size="sm" onClick={() => toggleHiddenBundle(id, false)}>
                      Forget
                    </Button>
                  }
                />
              ))}
          </SettingGroup>
        </PolicyFieldset>
        <small className="ui-field__hint ui-panel-note">
          {menuBarStatus?.mode === "native"
            ? "Uses the menu bar restriction built into current macOS. An app launched while the bar is collapsed is added to the visible list automatically."
            : "On this macOS version Devvisor widens a separator until the icons to its left move off-screen, like the original Hidden Bar. New icons appear on the hidden side; the per-app list applies on macOS 27 and later."}
        </small>
      </Panel>
  );
}
