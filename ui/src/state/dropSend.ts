// Files dragged onto the island while the phone (LocalSend) is on: two
// targets — send them to the phone (the one sent to last, or the only one
// around: its name is shown), or hand them to the chat. Where the pointer
// lets go decides (`data-drop-zone` under it); pure, so it is tested.

export type DropZone = "phone" | "chat";

/** Where dropped files go: the zone under the pointer, else the last one
 *  hovered, else the chat (as before the phone could take them) — only
 *  among what is on. */
export function dropDestination(under: DropZone | null, hovered: DropZone | null, chatOn: boolean, phoneOn: boolean): DropZone | null {
  const ok = (z: DropZone | null): z is DropZone => (z === "chat" && chatOn) || (z === "phone" && phoneOn);
  if (ok(under)) return under;
  if (ok(hovered)) return hovered;
  if (chatOn) return "chat";
  return phoneOn ? "phone" : null;
}

/** The zone at a point of the page (the drag's position is in physical pixels). */
export function zoneAt(x: number, y: number, scale: number): DropZone | null {
  const el = document.elementFromPoint(x / scale, y / scale);
  const z = el?.closest<HTMLElement>("[data-drop-zone]")?.dataset.dropZone;
  return z === "phone" || z === "chat" ? z : null;
}
