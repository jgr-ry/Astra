import { describe, expect, it } from "vitest";
import type { PhoneApp, WinNotification } from "../shared/bridge";
import { groups } from "../panel/views/notificationGroups";
import { asIphoneApps, IPHONE_KEYS, iphoneLogo, isIphoneApp } from "./iphoneApps";
import { callIn } from "./notifications";

const PL = "Microsoft.YourPhone_8wekyb3d8bbwe!App";
const pl = (id: number, title: string, body: string): WinNotification => ({ id, appId: PL, app: "Enlace Móvil", title, body, createdAtMs: id });
const app = (appId: string, key: string | null, name: string, title: string, body: string): PhoneApp => ({ appId, key, name, title, body });
const names: Record<string, string> = { whatsapp: "WhatsApp", messages: "Mensajes", phone: "Teléfono" };
const nameOf = (p: PhoneApp) => (p.key ? (names[p.key] ?? p.name) : p.name);

describe("the iPhone's apps behind Phone Link", () => {
  const items = [
    pl(5, "WhatsApp", "Marta\n¿Bajas?"),
    pl(4, "Messages", "BBVA\nTu código es 482913"),
    { id: 3, appId: "Outlook", app: "Outlook", title: "Factura", body: "Ya está", createdAtMs: 3 },
    pl(2, "WhatsApp", "Lucía\nHola"),
    pl(1, "Marta", "Un aviso que nada nombra"),
  ];
  const iphone = {
    "5": app("iphone:whatsapp", "whatsapp", "WhatsApp", "Marta", "¿Bajas?"),
    "4": app("iphone:messages", "messages", "Messages", "BBVA", "Tu código es 482913"),
    "2": app("iphone:whatsapp", "whatsapp", "WhatsApp", "Lucía", "Hola"),
  };

  it("shows each one as its app's, in the UI's language, without the app's name in the text", () => {
    const { items: shown, via } = asIphoneApps(items, iphone, nameOf);
    expect(shown[0]).toEqual({ id: 5, appId: "iphone:whatsapp", app: "WhatsApp", title: "Marta", body: "¿Bajas?", createdAtMs: 5 });
    expect(shown[1].app).toBe("Mensajes");
    // Windows' own apps and what Rust named nothing for stay as they are.
    expect(shown[2]).toBe(items[2]);
    expect(shown[4]).toBe(items[4]);
    // Opening an iPhone app's opens Phone Link.
    expect(via["iphone:whatsapp"]).toEqual({ appId: PL, app: "Enlace Móvil" });
    expect(via.Outlook).toBeUndefined();
  });

  it("groups them by iPhone app, apart from Phone Link's", () => {
    const g = groups(asIphoneApps(items, iphone, nameOf).items);
    expect(g.map((x) => [x.appId, x.items.map((n) => n.id)])).toEqual([
      ["iphone:whatsapp", [5, 2]],
      ["iphone:messages", [4]],
      ["Outlook", [3]],
      [PL, [1]],
    ]);
  });

  it("a call to the iPhone is the Phone app's, with who calls", () => {
    const shown = asIphoneApps([pl(9, "Marta", "Llamada entrante")], { "9": app("iphone:phone", "phone", "Phone", "Marta", "Llamada entrante") }, nameOf).items;
    expect(callIn(shown, { "9": { ringing: true, who: "Marta", video: false, news: true } }, (c) => c.ringing)).toEqual({
      id: 9,
      appId: "iphone:phone",
      app: "Teléfono",
      who: "Marta",
      video: false,
    });
  });

  it("has a drawing for each known app, and none for another", () => {
    for (const k of IPHONE_KEYS) {
      const url = iphoneLogo(k);
      expect(url).toMatch(/^data:image\/svg\+xml,/);
      const svg = decodeURIComponent(url!.slice("data:image/svg+xml,".length));
      expect(svg.startsWith("<svg")).toBe(true);
      expect(svg.endsWith("</svg>")).toBe(true);
    }
    expect(iphoneLogo("revolut")).toBeNull();
    expect(iphoneLogo(null)).toBeNull();
    expect(isIphoneApp("iphone:revolut")).toBe(true);
    expect(isIphoneApp(PL)).toBe(false);
  });
});
