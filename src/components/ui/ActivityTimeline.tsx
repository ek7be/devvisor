import type { ReactNode } from "react";
import type { ActivityEvent } from "../../types";
import { Badge } from "./Badge";

export interface ActivityDay {
  label: string;
  events: ActivityEvent[];
}

/** One compact entry: time, icon-free label, detail and optional tone badge. */
export function TimelineRow({
  event,
  time,
  detail,
  tone,
}: {
  event: ActivityEvent;
  time: string;
  detail?: ReactNode;
  tone?: "success" | "warning" | "danger" | "info" | "neutral";
}) {
  return (
    <div className="ui-timeline-row">
      <span className="ui-timeline-time">{time}</span>
      <span className="ui-timeline-body">
        <span className="ui-timeline-title">{event.title}</span>
        {detail && <span className="ui-timeline-detail">{detail}</span>}
      </span>
      {tone && <Badge tone={tone}>{event.kind}</Badge>}
    </div>
  );
}

/** Day-grouped activity list. Grouping and relative times are pure so the
 *  same component serves the Activity view and the Home disclosure. */
export function ActivityTimeline({
  days,
  renderEvent,
}: {
  days: ActivityDay[];
  renderEvent: (event: ActivityEvent) => ReactNode;
}) {
  if (days.length === 0) {
    return <p className="ui-note">No activity recorded in this session yet.</p>;
  }
  return (
    <div className="ui-timeline">
      {days.map((day) => (
        <section key={day.label} className="ui-timeline-day">
          <h3 className="ui-timeline-day-label">{day.label}</h3>
          <div className="ui-timeline-list">
            {day.events.map((event) => (
              <div key={event.id}>{renderEvent(event)}</div>
            ))}
          </div>
        </section>
      ))}
    </div>
  );
}

/** Bucket events into day labels (newest day first, events newest last within
 *  a day). Times are supplied by the caller so tests stay deterministic. */
export function groupByDay(
  events: ActivityEvent[],
  formatDay: (atUnix: number) => string,
): ActivityDay[] {
  const days: ActivityDay[] = [];
  for (const event of events) {
    const label = formatDay(event.at_unix);
    let day = days.find((entry) => entry.label === label);
    if (!day) {
      day = { label, events: [] };
      days.unshift(day);
    }
    day.events.push(event);
  }
  return days;
}

/** Compact relative time without a date library. */
export function relativeTime(atUnix: number, nowUnix: number): string {
  const seconds = Math.max(0, nowUnix - atUnix);
  if (seconds < 60) return "just now";
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  return `${Math.floor(hours / 24)}d ago`;
}
