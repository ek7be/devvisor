import { PROJECT_COLORS } from "../../constants/settings";
import type { ProjectMeta } from "../../types";
import { Button, Field, Select, SettingGroup, TextArea, TextField, Toggle } from "../ui";

/** UI-only project decoration. It deliberately lives beside — not inside —
 *  the safety sections: pins, labels and notes never become actions. */
export function ProjectMetaSection({
  projects,
  onChange,
  onRemove,
  onShowOnboarding,
}: {
  projects: Record<string, ProjectMeta>;
  onChange: (key: string, patch: Partial<ProjectMeta>) => void;
  onRemove: (key: string) => void;
  onShowOnboarding: () => void;
}) {
  const entries = Object.entries(projects).sort(([a], [b]) => a.localeCompare(b));
  return (
    <SettingGroup
      title="Project labels"
      hint="Pins, colours and notes for your projects."
      hintText="This is decoration only: a pin moves a project to the top of Home, a label replaces its title, a colour marks its dot and a note is searchable. Nothing here changes what Devvisor may scan or clean."
    >
      {entries.length === 0 && (
        <p className="ui-note">Right-click a row on Home to pin it or add a label and note.</p>
      )}
      {entries.map(([key, meta]) => (
        <div className="ui-project-meta" key={key}>
          <div className="ui-project-meta-head">
            <Toggle
              label={`Pin ${meta.label || key}`}
              checked={meta.pinned}
              onChange={(event) => onChange(key, { pinned: event.target.checked })}
            />
            <span className="ui-project-meta-path" title={key}>{key}</span>
            <Button size="sm" variant="ghost" onClick={() => onRemove(key)}>Forget</Button>
          </div>
          <Field label="Label" hint="shown in place of the detected name">
            <TextField
              value={meta.label}
              maxLength={80}
              aria-label={`Label for ${key}`}
              onChange={(event) => onChange(key, { label: event.target.value })}
            />
          </Field>
          <Field label="Colour" hint="project dot colour">
            <Select
              aria-label={`Colour for ${key}`}
              value={meta.color}
              options={[
                { value: "", label: "Default" },
                ...PROJECT_COLORS.map((color) => ({ value: color, label: color })),
              ]}
              onChange={(event) => onChange(key, { color: event.target.value })}
            />
          </Field>
          <Field label="Note" hint="searchable, up to 2000 characters">
            <TextArea
              rows={2}
              maxLength={2000}
              value={meta.note}
              aria-label={`Note for ${key}`}
              onChange={(event) => onChange(key, { note: event.target.value })}
            />
          </Field>
        </div>
      ))}
      <div className="ui-actions ui-actions--start">
        <Button size="sm" onClick={onShowOnboarding}>Show welcome again</Button>
      </div>
    </SettingGroup>
  );
}
