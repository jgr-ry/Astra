import { describe, expect, it } from "vitest";
import { noteAfterHangUp, previewInfo } from "./callControls";

describe("call controls", () => {
  it("says what happened after Colgar", () => {
    expect(noteAfterHangUp("sent", "direct")).toBeNull();
    // Zoom asks first: the page says to confirm there.
    expect(noteAfterHangUp("sent", "confirm")).toBe("confirm");
    expect(noteAfterHangUp("opened", "direct")).toBe("hangUpThere");
    expect(noteAfterHangUp("notFound", "direct")).toBe("notFound");
    expect(noteAfterHangUp(null, "direct")).toBe("failed");
  });
  it("offers Colgar in the preview only where ASTRA would (Teams, Zoom)", () => {
    expect(previewInfo("Microsoft Teams").hangUp).toBe("direct");
    expect(previewInfo("Zoom").hangUp).toBe("confirm");
    expect(previewInfo("Discord").hangUp).toBeNull();
    expect(previewInfo("Google Chrome").hangUp).toBeNull();
  });
});
