import { describe as suite, expect, it } from "vitest";
import { Catalog } from "../../shared/i18n";
import type { IntegrationCard } from "../../shared/bridge";
import { describe, money } from "./integrationLines";

const c = new Catalog("en-US");
const card = (data: Record<string, unknown>): IntegrationCard => ({ data, error: null, updatedAtMs: 0 });
// Intl puts a narrow no-break space in some currency formats: compare plain.
const plain = (s: string) => s.replace(/\s/g, " ");

suite("integration tiles", () => {
  it("money: minor units by each currency's own decimals, and an unknown code still reads", () => {
    expect(plain(money(c, 123_456, "eur"))).toBe("€1,234.56");
    expect(plain(money(c, 1500, "jpy"))).toBe("¥1,500");
    expect(plain(money(c, 1050, "usd"))).toBe("$10.50");
    expect(plain(money(c, 1050, "zzz"))).toMatch(/10\.5/);
    expect(plain(money(c, 1050, "not a code"))).toBe("10.5 NOT A CODE");
  });

  it("GitHub: a review comes first, then a red CI, then how CI is going", () => {
    const pr = (title: string, ci: string | null) => ({ title, url: `https://github.com/a/b/pull/${title}`, ci });
    const reviews = describe(c, "github", card({ login: "me", prs: [pr("1", "failure")], reviews: [{ title: "Please look", url: "" }] }));
    expect(reviews.sub).toBe("Please look");
    const red = describe(c, "github", card({ login: "me", prs: [pr("ok", "success"), pr("broken", "failure")], reviews: [] }));
    expect(red.main).toBe("broken");
    expect(red.state).toBe("bad");
    const going = describe(c, "github", card({ login: "me", prs: [pr("a", "pending"), pr("b", "success")], reviews: [] }));
    expect(going.state).toBe("neutral");
    const green = describe(c, "github", card({ login: "me", prs: [pr("b", "success")], reviews: [] }));
    expect(green.state).toBe("ok");
    // No pull requests: a red default branch first, else the year's contributions.
    const main = describe(c, "github", card({ login: "me", prs: [], reviews: [], repos: [{ repo: "me/site", url: "", branch: "main", ci: "failure" }] }));
    expect([main.main, main.state]).toEqual(["site", "bad"]);
    const none = describe(c, "github", card({ login: "me", prs: [], reviews: [], repos: [], activity: { total: 42, weeks: [] } }));
    expect(none.sub).toContain("42");
    expect(none.sub).toContain("me");
  });

  it("Cal.com: the next booking whatever order they came in; past ones skipped", () => {
    const now = Date.now();
    const at = (h: number) => new Date(now + h * 3_600_000).toISOString();
    const line = describe(
      c,
      "calcom",
      card({ bookings: [{ title: "Later", start: at(5) }, { title: "Gone", start: at(-3) }, { title: "Next", start: at(1) }] }),
    );
    expect(line.main).toBe("Next");
  });

  it("Notion: a malformed edit date leaves the line empty instead of failing", () => {
    const line = describe(c, "notion", card({ pages: [{ title: "Plan", lastEditedAt: "garbage", url: "" }] }));
    expect(line.main).toBe("Plan");
    expect(line.sub).toBe("");
  });
});
