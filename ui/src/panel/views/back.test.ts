import { describe, expect, it } from "vitest";
import { timeColumn } from "./backLayout";

describe("«Buenos días» time column", () => {
  it("widens for every line of a part when one time is long", () => {
    expect(timeColumn([{ time: "9:30" }, { time: "Todo el día" }])).toBe("70px");
    expect(timeColumn([{ time: "10:42 PM" }])).toBe("70px");
  });
  it("stays narrow for short times or none", () => {
    expect(timeColumn([{ time: "9:30" }, { time: "18:05" }])).toBe("38px");
    expect(timeColumn([{}])).toBe("38px");
  });
});
