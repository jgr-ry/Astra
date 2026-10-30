// Unirse a reuniones (ADR 0022): a video call in today's calendar can be
// joined from the drop from a quarter of an hour before it starts until it
// ends. Rust keeps the link and opens it (`todayBridge.join`); the page only
// knows which service it is.

import { todayBridge, type DayEvent, type MeetingService } from "./bridge";

/** How long before the start "Join" appears. */
export const JOIN_BEFORE = 15 * 60_000;

export const SERVICE_NAMES: Record<MeetingService, string> = {
  meet: "Google Meet",
  teams: "Microsoft Teams",
  zoom: "Zoom",
  webex: "Webex",
};

/** The event is a video call about to start, or going on. */
export function joinable(e: Pick<DayEvent, "join" | "start" | "end" | "allDay">, now: number): boolean {
  return !!e.join && !e.allDay && e.start - now <= JOIN_BEFORE && e.end > now;
}

/** A place that is only the call's link says nothing a "Join" button does not. */
export function isLink(place: string | null | undefined): boolean {
  return !!place && /^https?:\/\/\S+$/i.test(place.trim());
}

export function join(e: Pick<DayEvent, "uid" | "start">): void {
  void todayBridge.join(e.uid, e.start);
}
