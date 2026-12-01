import { FiActivity, FiPower, FiShield } from "react-icons/fi";
import { SORT_OPTIONS } from "../../constants/settings";
import type { SettingsDraft } from "../../hooks/useSettingsDraft";
import { Field, NumberRow, Panel, SegmentedField, SettingGroup, TextArea, ToggleRow } from "../ui";
import { MonitoringSection } from "./MonitoringSection";
import { PolicyFieldset } from "./PolicyFieldset";

export function GeneralSection(draft: SettingsDraft) {
  const { general, portsText, runtimesText, patchGeneral, setPortsText, setRuntimesText } = draft;
  return (
      <Panel>
        <SettingGroup
          title="Scanning"
          hint="One switch for everything Devvisor watches."
          hintText="Monitoring is one switch for dev servers, health probes and Docker/Podman. Turning it off stops all background scans, clears the Home list and hides every container entry point. The intervals below only apply while it is on."
          Icon={FiActivity}
        >
          <ToggleRow
            title="Monitoring"
            onText="On · dev servers, health and containers are watched"
            offText="Off · nothing is scanned and the Home list is empty"
            hintText="One switch for every background scan: discovers local dev servers, probes their loopback health routes, reads project icons and tray counts, and polls Docker/Podman through the local engine socket. Turning it off clears the Home list and hides all container controls; nothing is sent over the network either way."
            Icon={FiActivity}
            checked={general.monitoring_enabled}
            onChange={(checked) => patchGeneral({ monitoring_enabled: checked })}
          />
          <PolicyFieldset label="Scanning policy" disabled={!general.monitoring_enabled}>
            <NumberRow
              title="Refresh interval"
              description="Seconds between full inventory scans"
              hintText="A full scan re-enumerates servers and containers, rebuilds stacks and refreshes the status dots. Lower values keep the list fresher but use more CPU and disk activity; 2 seconds is the default and 0.5 the minimum."
              label="Refresh interval"
              unit="s"
              min={0.5}
              max={60}
              step={0.5}
              scale={1000}
              value={general.scan_interval_ms}
              onChange={(value) => patchGeneral({ scan_interval_ms: value })}
            />
            <NumberRow
              title="Health interval"
              description="Seconds between loopback health probes"
              hintText="Minimum age of a cached health result before Devvisor probes the framework again. Longer intervals reduce traffic to busy local servers; each probe is a loopback request only."
              label="Health interval"
              unit="s"
              min={1}
              max={300}
              step={1}
              scale={1000}
              value={general.health_interval_ms}
              onChange={(value) => patchGeneral({ health_interval_ms: value })}
            />

            <SegmentedField
              label="Default sort"
              hintText="Order used for servers and containers when the app next opens: port number, project name, CPU or memory. Changing it takes effect on the next session."
              value={general.default_sort}
              options={SORT_OPTIONS}
              onChange={(value) => patchGeneral({ default_sort: value })}
            />
          </PolicyFieldset>
        </SettingGroup>

        <SettingGroup
          title="Startup"
          hint="Devvisor lives in the menu bar, so it opens quietly in the background."
          hintText="Devvisor is a menu-bar app: it starts quietly and stays out of your way. This choice only controls whether it is registered to start when you sign in."
          Icon={FiPower}
        >
          <ToggleRow
            title="Launch at login"
            description="Start Devvisor automatically when you sign in to this computer"
            hintText="Registers Devvisor with your OS so it starts when you sign in and waits in the menu bar. Turning it off removes that registration; the app never opens a visible window at login."
            checked={general.launch_at_login}
            onChange={(checked) => patchGeneral({ launch_at_login: checked })}
          />
        </SettingGroup>

        <SettingGroup
          title="Safety"
          hint="Limits what actions may target."
          hintText="These lists narrow what Devvisor is willing to touch. They are a safety net, not a speed setting — stricter values mean fewer things can be stopped or treated as privileged."
          Icon={FiShield}
        >
          <Field
            label="Privileged port allowlist"
            hint="one port per line — normally none are scanned"
            hintText="Ports below 1024 are ignored by default because they are usually system services. Add a port only for a dev server you trust; enter one port per line, and invalid entries are dropped on save."
          >
            <TextArea
              rows={2}
              value={portsText}
              onChange={(event) => setPortsText(event.target.value)}
              placeholder={"80\n443"}
            />
          </Field>

          <Field
            label="Allowed runtimes"
            hint="one executable name per line — only these may be stopped"
            hintText="Only executables named here may be stopped or restarted, so a stray process cannot be signalled by mistake. One executable base name per line; leaving the list empty restores the built-in allowlist."
          >
            <TextArea rows={3} value={runtimesText} onChange={(event) => setRuntimesText(event.target.value)} />
          </Field>
        </SettingGroup>

        <MonitoringSection {...draft} />
      </Panel>
  );
}
