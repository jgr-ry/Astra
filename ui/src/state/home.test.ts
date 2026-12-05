import { describe, expect, it } from "vitest";
import type { HomeAlert, HomeTile } from "../shared/bridge";
import { Catalog } from "../shared/i18n";
import { buildActions } from "../panel/actions";
import { availableViews, chooseView, DEFAULT_PAGES } from "../panel/router";
import {
  choose,
  degrees,
  entityMatches,
  homePaletteItems,
  moveChosen,
  nextAlert,
  optimistic,
  sampleStatus,
  tapAction,
  tileStateText,
} from "./home";

const tiles = sampleStatus("house")!.tiles;
const byId = (id: string) => tiles.find((t) => t.id === id)!;
const es = new Catalog("es-ES");
const st = (k: string, a?: Record<string, string | number>) =>
  es.t(`home.state.${k}`, a);

describe("the smart home's tiles", () => {
  it("a tap toggles, runs a scene or a script, and does nothing to a camera or what is gone", () => {
    expect(tapAction(byId("light.salon"))).toBe("toggle");
    expect(tapAction(byId("cover.persiana"))).toBe("toggle");
    expect(tapAction(byId("scene.noche"))).toBe("run");
    expect(tapAction(byId("script.regar"))).toBe("run");
    expect(tapAction(byId("camera.puerta"))).toBeNull();
    expect(tapAction({ ...byId("light.salon"), available: false })).toBeNull();
  });

  it("answers a tap at once, as Home Assistant will", () => {
    const salon = byId("light.salon");
    expect(optimistic(salon, "toggle")).toMatchObject({
      on: false,
      brightness: null,
    });
    expect(optimistic(byId("light.cocina"), "toggle")).toMatchObject({
      on: true,
    });
    expect(optimistic(salon, "brightness", 30)).toMatchObject({
      on: true,
      brightness: 30,
    });
    expect(optimistic(salon, "brightness", 0)).toMatchObject({
      on: false,
      brightness: null,
    });
    expect(optimistic(salon, "brightness", 250).brightness).toBe(100);
    expect(optimistic(byId("climate.termostato"), "warmer").targetTemp).toBe(
      21.5,
    );
    expect(optimistic(byId("climate.termostato"), "cooler").targetTemp).toBe(
      20.5,
    );
    // A scene has no on or off.
    expect(optimistic(byId("scene.noche"), "toggle")).toEqual(
      byId("scene.noche"),
    );
  });

  it("says each tile's state in words", () => {
    expect(tileStateText(byId("light.salon"), st, "es-ES")).toBe("60 %");
    expect(tileStateText(byId("light.cocina"), st, "es-ES")).toBe("Apagada");
    expect(tileStateText(byId("switch.enchufe_tele"), st, "es-ES")).toBe(
      "Encendido",
    );
    expect(tileStateText(byId("cover.persiana"), st, "es-ES")).toBe(
      "Abierta 62 %",
    );
    expect(
      tileStateText(
        { ...byId("cover.persiana"), state: "closing" },
        st,
        "es-ES",
      ),
    ).toBe("Cerrando…");
    expect(tileStateText(byId("climate.termostato"), st, "es-ES")).toBe(
      "Ahora 19,5°",
    );
    expect(
      tileStateText({ ...byId("light.salon"), available: false }, st, "es-ES"),
    ).toBe("No disponible");
    expect(degrees(19.5, "en-US")).toBe("19.5°");
  });

  it("an alert's picture updates the card on show, never a card gone", () => {
    const a: HomeAlert = {
      id: 3,
      update: false,
      entity: "binary_sensor.puerta",
      name: "Puerta",
      kind: "door",
      snapshot: null,
    };
    expect(nextAlert(null, a)).toEqual({ alert: a, isNew: true });
    const pic = { ...a, update: true, snapshot: "data:image/jpeg;base64,AA" };
    expect(nextAlert(a, pic)).toEqual({ alert: pic, isNew: false });
    expect(nextAlert(null, pic)).toEqual({ alert: null, isNew: false });
    expect(nextAlert({ ...a, id: 4 }, pic).alert?.id).toBe(4);
  });
});

describe("the smart home in the palette", () => {
  it("offers the change each tile would make first, by name", () => {
    const items = homePaletteItems(tiles, (k, a) =>
      es.t(`palette.actions.home.${k}`, a),
    );
    const labels = items.map((i) => i.label);
    expect(labels).toContain("Apagar Luz salón");
    expect(labels).toContain("Encender Cocina");
    expect(labels.indexOf("Encender Cocina")).toBeLessThan(
      labels.indexOf("Apagar Cocina"),
    );
    expect(labels).toContain("Activar escena Noche");
    expect(labels).toContain("Ejecutar Regar plantas");
    expect(labels).toContain("Cerrar Persiana");
    expect(items.some((i) => i.tile.kind === "camera")).toBe(false);
    expect(
      homePaletteItems(
        [{ ...byId("light.salon"), available: false }],
        (k) => k,
      ),
    ).toEqual([]);
  });

  it("are palette actions that act on the tile", () => {
    const acted: [string, string][] = [];
    const f = { smartHome: true } as never;
    const list = buildActions(es, {
      features: f,
      hasMedia: false,
      playing: false,
      media: () => {},
      dnd: false,
      setDnd: () => {},
      newChat: () => {},
      agentSession: null,
      quit: () => {},
      close: () => {},
      home: { tiles, act: (t: HomeTile, a) => acted.push([t.id, a]) },
    });
    const on = list.find((a) => a.label === "Encender Cocina")!;
    expect(on.keywords).toContain("Cocina");
    on.run();
    expect(acted).toEqual([["light.cocina", "on"]]);
    // Without the feature (or not set up): none.
    expect(
      buildActions(es, {
        features: f,
        hasMedia: false,
        playing: false,
        media: () => {},
        dnd: false,
        setDnd: () => {},
        newChat: () => {},
        agentSession: null,
        quit: () => {},
        close: () => {},
      }).some((a) => a.id.startsWith("home-")),
    ).toBe(false);
  });
});

describe("the Casa page and its alert in the panel", () => {
  it("is a page with tiles to show, in the user's order", () => {
    expect(DEFAULT_PAGES.map((p) => p.id)).toContain("smartHome");
    expect(
      availableViews({
        approval: false,
        agent: false,
        media: false,
        smartHome: true,
      }),
    ).toContain("smartHome");
    expect(
      availableViews({ approval: false, agent: false, media: false }),
    ).not.toContain("smartHome");
  });

  it("the alert shows while it is there, never over a permission request", () => {
    const v = availableViews({
      approval: false,
      agent: false,
      media: false,
      smartHome: true,
    });
    expect(chooseView(v, "homeAlert", { homeAlert: true })).toBe("homeAlert");
    expect(chooseView(v, "homeAlert")).toBe(v[0]);
    expect(chooseView(["approval"], "homeAlert", { homeAlert: true })).toBe(
      "homeAlert",
    );
  });
});

describe("Settings › Casa's picker", () => {
  const e = {
    id: "light.salon_grande",
    name: "Luz salón",
    domain: "light",
    state: "on",
    tile: "light" as const,
    alert: null,
  };
  it("finds by name or id, accents aside", () => {
    expect(entityMatches(e, "salon")).toBe(true);
    expect(entityMatches(e, "LUZ grande")).toBe(true);
    expect(entityMatches(e, "cocina")).toBe(false);
    expect(entityMatches(e, "")).toBe(true);
  });
  it("keeps at most the maximum, once each, and moves them", () => {
    expect(choose(["a"], "b", true, 2)).toEqual(["a", "b"]);
    expect(choose(["a", "b"], "c", true, 2)).toEqual(["a", "b"]);
    expect(choose(["a"], "a", true, 2)).toEqual(["a"]);
    expect(choose(["a", "b"], "a", false, 2)).toEqual(["b"]);
    expect(moveChosen(["a", "b", "c"], "c", -1)).toEqual(["a", "c", "b"]);
    expect(moveChosen(["a", "b"], "a", -1)).toEqual(["a", "b"]);
  });
});
