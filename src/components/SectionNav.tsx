import type { View } from "./Header";
import { Segmented } from "./ui";

export interface SectionDef {
  id: string;
  label: string;
  shortLabel: string;
}

/** Sections of the two views that are split into a compact segmented switch. */
export const SECTIONS = {
  activity: [
    { id: "timeline", label: "Timeline", shortLabel: "Timeline" },
    { id: "ports", label: "Ports", shortLabel: "Ports" },
  ],
  cleanup: [
    { id: "disk-health", label: "Disk health", shortLabel: "Disk health" },
    { id: "dev-environment", label: "Dev environment", shortLabel: "Dev env" },
    { id: "container-cleanup", label: "Container engine", shortLabel: "Containers" },
  ],
  settings: [
    { id: "general", label: "General settings", shortLabel: "General" },
    { id: "cleanup-config", label: "Cleanup settings", shortLabel: "Cleanup" },
    { id: "appearance", label: "Appearance", shortLabel: "Appearance" },
    { id: "wellness", label: "Wellness", shortLabel: "Wellness" },
    { id: "menu-bar", label: "Menu bar (macOS)", shortLabel: "Menu bar" },
  ],
} satisfies Record<string, SectionDef[]>;

export type SectionView = keyof typeof SECTIONS;

export function isSectionView(view: View): view is SectionView {
  return view === "activity" || view === "cleanup" || view === "settings";
}

export function firstSection(view: SectionView): string {
  return SECTIONS[view][0]!.id;
}

/** Segmented switch under the header: one focused section per screen. */
export function SectionNav({
  view,
  active,
  onChange,
  showMenuBar = false,
  showContainers = true,
}: {
  view: SectionView;
  active: string;
  onChange: (id: string) => void;
  /** Menu-bar hiding exists on macOS only; other platforms omit the segment. */
  showMenuBar?: boolean;
  /** The Monitoring switch can remove the container segment everywhere. */
  showContainers?: boolean;
}) {
  const sections = SECTIONS[view].filter(
    (section) =>
      (showMenuBar || section.id !== "menu-bar") &&
      (showContainers || section.id !== "container-cleanup"),
  );
  return (
    <div className="ui-section-switch">
      <Segmented
        value={active}
        options={sections.map(({ id, label, shortLabel }) => ({
          value: id,
          label: shortLabel,
          title: label,
        }))}
        onChange={onChange}
        label={`${view === "activity" ? "Activity" : view === "cleanup" ? "Cleanup" : "Settings"} sections`}
      />
    </div>
  );
}
