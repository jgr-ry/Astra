// Files dragged onto the island: where they can be let go (ADR 0021, 0026).
// The tray keeps them at hand (nothing leaves the PC); the phone (LocalSend:
// the one sent to last, or the only one around) and the chat beside it, each
// while it is on. Where the pointer lets go decides (`data-drop-zone` under
// it); pure, so it is tested.

export type DropZone = "tray" | "phone" | "chat";

/** In the order they are shown, and the first is where files go when let go
 *  on none: the one that only keeps them, else the chat, else the phone. */
export function dropZones(on: { tray: boolean; chat: boolean; phone: boolean }): DropZone[] {
  return (["tray", "chat", "phone"] as const).filter((z) => on[z]);
}

/** Where dropped files go: the zone under the pointer, else the last one
 *  hovered, else the first — only among what is on. */
export function dropDestination(under: DropZone | null, hovered: DropZone | null, zones: DropZone[]): DropZone | null {
  const on = (z: DropZone | null): z is DropZone => z !== null && zones.includes(z);
  if (on(under)) return under;
  if (on(hovered)) return hovered;
  return zones[0] ?? null;
}

/** The zone at a point of the page (the drag's position is in physical pixels). */
export function zoneAt(x: number, y: number, scale: number): DropZone | null {
  const el = document.elementFromPoint(x / scale, y / scale);
  const z = el?.closest<HTMLElement>("[data-drop-zone]")?.dataset.dropZone;
  return z === "tray" || z === "phone" || z === "chat" ? z : null;
}
