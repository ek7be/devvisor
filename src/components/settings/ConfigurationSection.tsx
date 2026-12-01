import { useState } from "react";
import { exportSettingsBundle, importSettingsBundle, loadProfile } from "../../api";
import type { Settings, SettingsImportPreview } from "../../types";
import { Button, Field, Select, SettingGroup, TextArea, TextField } from "../ui";

/** Configuration group: export, import (explicit preview + confirmation) and
 *  named profiles. Import never applies a file without a second click. */
export function ConfigurationSection({
  settings,
  profiles,
  onSaveProfile,
  onApply,
}: {
  settings: Settings;
  profiles: string[];
  onSaveProfile: (name: string) => void;
  onApply: (settings: Settings) => void;
}) {
  const [text, setText] = useState("");
  const [preview, setPreview] = useState<SettingsImportPreview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [profileName, setProfileName] = useState("");
  const [selectedProfile, setSelectedProfile] = useState("");

  const showPreview = (next: SettingsImportPreview | null, message: string | null) => {
    setPreview(next);
    setError(message);
  };

  const prepareImport = async () => {
    try {
      showPreview(await importSettingsBundle(text), null);
    } catch (cause) {
      showPreview(null, cause instanceof Error ? cause.message : String(cause));
    }
  };

  const prepareProfile = async (name: string) => {
    if (!name) return;
    try {
      showPreview(await loadProfile(name), null);
    } catch (cause) {
      showPreview(null, cause instanceof Error ? cause.message : String(cause));
    }
  };

  return (
    <SettingGroup
      title="Configuration"
      hint="Move settings between machines or save named setups."
      hintText="A settings bundle is a versioned JSON document. Import is previewed first and applies only after you confirm; background workers restart when the imported sections differ from the current ones. Nothing is uploaded."
    >
      <div className="ui-actions ui-actions--start">
        <Button size="sm" onClick={() => {
          void exportSettingsBundle().then((bundle) => {
            const blob = new Blob([bundle], { type: "application/json" });
            const url = URL.createObjectURL(blob);
            const anchor = document.createElement("a");
            anchor.href = url;
            anchor.download = "devvisor-settings.json";
            document.body.appendChild(anchor);
            anchor.click();
            anchor.remove();
            URL.revokeObjectURL(url);
          }).catch((cause: unknown) => setError(
            cause instanceof Error ? cause.message : String(cause),
          ));
        }}>
          Export settings
        </Button>
      </div>

      <Field label="Import bundle" hint="paste a settings JSON document">
        <TextArea
          rows={4}
          value={text}
          aria-label="Settings bundle to import"
          onChange={(event) => setText(event.target.value)}
          placeholder={"{\"version\":1,…}"}
        />
      </Field>
      <div className="ui-actions ui-actions--start">
        <Button size="sm" onClick={() => void prepareImport()} disabled={!text.trim()}>
          Preview import
        </Button>
      </div>

      <Field label="Profiles" hint="save a named copy of the current settings">
        <div className="ui-profile-row">
          <TextField
            value={profileName}
            aria-label="New profile name"
            placeholder="work"
            onChange={(event) => setProfileName(event.target.value)}
          />
          <Button size="sm" onClick={() => onSaveProfile(profileName)} disabled={!profileName.trim()}>
            Save
          </Button>
        </div>
      </Field>
      <Field label="Load profile" hint="a saved profile is previewed before it applies">
        <div className="ui-profile-row">
          <Select
            aria-label="Profile to load"
            value={selectedProfile}
            options={[
              { value: "", label: "Choose…" },
              ...profiles.map((name) => ({ value: name, label: name })),
            ]}
            onChange={(event) => setSelectedProfile(event.target.value)}
          />
          <Button size="sm" onClick={() => void prepareProfile(selectedProfile)} disabled={!selectedProfile}>
            Preview
          </Button>
        </div>
      </Field>

      {error && <p className="ui-note ui-note--warning" role="alert">{error}</p>}
      {preview && (
        <div className="ui-import-preview" role="group" aria-label="Import preview">
          <p className="ui-note ui-note--warning">
            Applying this will replace the selected sections and restart the affected workers.
          </p>
          <p className="ui-note">
            Version {preview.version} · changes: {preview.changed_sections.join(", ") || "no visible changes"}
          </p>
          <div className="ui-actions ui-actions--start">
            <Button
              size="sm"
              variant="danger"
              onClick={() => {
                onApply(preview.settings);
                setPreview(null);
                setText("");
              }}
            >
              Confirm import
            </Button>
            <Button size="sm" variant="ghost" onClick={() => setPreview(null)}>Cancel</Button>
          </div>
        </div>
      )}
    </SettingGroup>
  );
}
