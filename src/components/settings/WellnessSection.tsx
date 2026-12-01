import { FiActivity, FiClock, FiSliders, FiVolume2 } from "react-icons/fi";
import { WELLNESS_PROFILES } from "../../constants/settings";
import type { SettingsDraft } from "../../hooks/useSettingsDraft";
import type { WellnessState } from "../../types";
import {
  Button,
  IconButton,
  Panel,
  PresetGroup,
  SettingGroup,
  SettingRow,
  StepperRow,
  TimeRangeTimeline,
  Toggle,
  ToggleRow,
} from "../ui";
import { PolicyFieldset } from "./PolicyFieldset";
import { describePace } from "./shared";

export function WellnessSection({
  wellness,
  wellnessProfile,
  patchWellness,
  selectWellnessProfile,
  wellnessState,
  showTestNotification,
  onPauseWellness,
  onSnoozeWellness,
  onTestNotification,
  onPreviewSound,
}: SettingsDraft & {
  wellnessState: WellnessState | null;
  showTestNotification: boolean;
  onPauseWellness: (paused: boolean) => void;
  onSnoozeWellness: () => void;
  onTestNotification: () => void;
  onPreviewSound: (kind: "eye" | "move") => void;
}) {
  return (
      <Panel>
        <ToggleRow
          title="Break reminders"
          onText="On · native notifications to rest your eyes and move"
          offText="Off · no reminders are sent"
          hintText="Devvisor sends local desktop reminders to rest your eyes and to stand up and move. Turning this off stops the reminders; nothing is sent over the network."
          label="Enable break reminders"
          checked={wellness.enabled}
          onChange={(checked) => patchWellness({ enabled: checked })}
        />
        <PolicyFieldset label="Break reminders policy" disabled={!wellness.enabled}>
          <SettingRow
            title="This session"
            hintText="Pause and snooze also live in the menu bar. Paused reminders resume only when you resume; snoozed ones return after an hour."
            description={
              wellnessState?.snoozed
                ? "Snoozed for an hour · also in the tray menu"
                : wellnessState?.paused
                  ? "Paused until you resume · also in the tray menu"
                  : "Running · also in the tray menu"
            }
            control={
              <>
                <Button
                  onClick={() => onPauseWellness(!wellnessState?.paused)}
                  disabled={!wellnessState}
                >
                  {wellnessState?.paused ? "Resume" : "Pause"}
                </Button>
                <Button
                  onClick={onSnoozeWellness}
                  disabled={!wellnessState || wellnessState.snoozed}
                >
                  Snooze 1 hour
                </Button>
              </>
            }
          />

          <PresetGroup
            title="Reminder pace"
            hint="One choice sets both intervals."
            hintText="Pace sets both reminder intervals at once. Each reminder still has its own on/off switch below."
            Icon={FiSliders}
            controlLabel="Reminder pace"
            pickerHintText="Gentle, Standard and Frequent set the eye and walk intervals together. Custom reveals each interval so you can tune them separately."
            description={describePace(wellness)}
            value={wellnessProfile}
            options={WELLNESS_PROFILES}
            onChange={selectWellnessProfile}
          />

          <SettingGroup
            title="Reminders"
            hint="Each one can be switched off on its own."
            hintText="Each reminder has its own switch, and a sound preview button when sound is on. A reminder missed while the app is away is skipped, never queued."
            Icon={FiActivity}
          >
            <SettingRow
              title="Eye break"
              description={`Look about 20 feet away for ${wellness.eye_break_seconds} seconds`}
              hintText="A reminder to look about 20 feet away, following the 20-20-20 rule. The menu bar shows a countdown while the break runs; click it to stop early and reopen Devvisor."
              control={
                <>
                  <IconButton
                    label="Preview eye break sound"
                    size="sm"
                    variant="ghost"
                    disabled={!wellness.sound_enabled}
                    onClick={() => onPreviewSound("eye")}
                  >
                    <FiVolume2 aria-hidden="true" />
                  </IconButton>
                  <Toggle
                    aria-label="Enable eye break reminder"
                    checked={wellness.eye_break_enabled}
                    onChange={(event) => patchWellness({ eye_break_enabled: event.target.checked })}
                  />
                </>
              }
            />
            {wellnessProfile === "custom" && wellness.eye_break_enabled && (
              <StepperRow
                title="Eye break interval"
                description="From 1 to 480 minutes"
                hintText="Minutes between eye reminders. Only shown for Custom pace; the named presets set this for you."
                value={wellness.eye_interval_minutes}
                min={1}
                max={480}
                unit="min"
                onChange={(value) => patchWellness({ eye_interval_minutes: value })}
              />
            )}

            <SettingRow
              title="Move"
              description={`Stand up, stretch, and walk it off for ${wellness.move_break_minutes} min`}
              hintText="A reminder to stand up, stretch and walk for a few minutes. How long the break lasts is set under Break length below."
              control={
                <>
                  <IconButton
                    label="Preview move sound"
                    size="sm"
                    variant="ghost"
                    disabled={!wellness.sound_enabled}
                    onClick={() => onPreviewSound("move")}
                  >
                    <FiVolume2 aria-hidden="true" />
                  </IconButton>
                  <Toggle
                    aria-label="Enable move reminder"
                    checked={wellness.move_enabled}
                    onChange={(event) => patchWellness({ move_enabled: event.target.checked })}
                  />
                </>
              }
            />
            {wellnessProfile === "custom" && wellness.move_enabled && (
              <StepperRow
                title="Move interval"
                description="From 1 to 720 minutes"
                hintText="Minutes between walk reminders. Only shown for Custom pace; the named presets set this for you."
                value={wellness.move_interval_minutes}
                min={1}
                max={720}
                unit="min"
                onChange={(value) => patchWellness({ move_interval_minutes: value })}
              />
            )}

            <ToggleRow
              title="Quiet hours"
              description="Skip reminders overnight"
              hintText="Reminders due inside the quiet window are skipped, not delayed. The window may cross midnight — for example 22:00 to 07:00."
              label="Enable quiet hours"
              checked={wellness.quiet_hours_enabled}
              onChange={(checked) => patchWellness({ quiet_hours_enabled: checked })}
            />
            {wellness.quiet_hours_enabled && (
              <div className="ui-setting-fields">
                <TimeRangeTimeline
                  label="Quiet hours"
                  startLabel="Quiet from"
                  endLabel="Quiet until"
                  startMinute={wellness.quiet_start_minute}
                  endMinute={wellness.quiet_end_minute}
                  emptyLabel="No quiet window — drag a handle to set one"
                  onChange={(startMinute, endMinute) =>
                    patchWellness({ quiet_start_minute: startMinute, quiet_end_minute: endMinute })
                  }
                />
              </div>
            )}
          </SettingGroup>

          <SettingGroup
            title="Break length"
            hint="The menu bar counts this down when a break starts; click it to stop and reopen Devvisor."
            hintText="How long each break lasts once its reminder fires. The menu bar shows the countdown; click it at any time to end the break early and reopen Devvisor."
            Icon={FiClock}
          >
            <StepperRow
              title="Eye rest"
              description="Seconds to rest your eyes after its reminder"
              hintText="Seconds the eye break countdown runs after its reminder. Click the countdown in the menu bar to end it early."
              label="Eye rest length"
              value={wellness.eye_break_seconds}
              min={1}
              max={300}
              unit="s"
              onChange={(value) => patchWellness({ eye_break_seconds: value })}
            />
            <StepperRow
              title="Walk break"
              description="Minutes to stand up and move after its reminder"
              hintText="Minutes the walk break countdown runs after its reminder. Click the countdown in the menu bar to end it early."
              label="Walk break length"
              value={wellness.move_break_minutes}
              min={1}
              max={120}
              unit="min"
              onChange={(value) => patchWellness({ move_break_minutes: value })}
            />
          </SettingGroup>

          <SettingGroup
            title="Sound"
            hint="A short chime with each delivered reminder."
            hintText="An opt-in chime plays with each delivered reminder. The speaker buttons beside each reminder audition the sound without sending a notification."
            Icon={FiVolume2}
          >
            <ToggleRow
              title="Notification sound"
              description="Off by default · use the speaker buttons above to preview each chime"
              hintText="Off by default. When on, a soft two-note bell plays with the eye break and a three-note triad with the walk break."
              label="Enable reminder sound"
              checked={wellness.sound_enabled}
              onChange={(checked) => patchWellness({ sound_enabled: checked })}
            />
          </SettingGroup>
        </PolicyFieldset>
        {showTestNotification && (
          <SettingRow
            title="Test notification"
            description="Send a sample now to confirm notifications — and sound when enabled — reach your desktop"
            hintText="Sends a sample desktop notification now, with its chime if sound is on, so you can confirm reminders will reach you."
            control={<Button onClick={onTestNotification}>Send test</Button>}
          />
        )}
        <small className="ui-field__hint ui-panel-note">
          A missed reminder is skipped, not queued — your next nudge arrives a full interval later.
        </small>
      </Panel>
  );
}
