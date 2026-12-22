import { describe, expect, it } from "vitest";
import type { PlanAccount } from "@/lib/types";
import { behind, joined } from "./plan";

const account = (id: string, status: Partial<PlanAccount["status"]>): PlanAccount => ({
  id,
  kind: "claude_code",
  name: id,
  primary: false,
  shared: true,
  mismatch: false,
  status: { installed: true, connected: true, signedIn: true, ...status },
});
const newer = { models: ["Opus 5.6"], version: "2.1.354" };

describe("an older Claude Code", () => {
  it("is reported once, for the first account in use", () => {
    expect(behind([account("a", {}), account("b", { newer }), account("c", { newer })])?.id).toBe(
      "b",
    );
  });

  it("stays quiet when nobody uses it", () => {
    expect(behind([account("a", { newer, connected: false })])).toBeUndefined();
    expect(behind([account("a", { newer, signedIn: false })])).toBeUndefined();
  });

  it("lists the models like a sentence", () => {
    expect(joined(["Opus 5.6"])).toBe("Opus 5.6");
    expect(joined(["Opus 5.6", "Sonnet 5.6", "Fable 5.2"])).toBe(
      "Opus 5.6, Sonnet 5.6 and Fable 5.2",
    );
    expect(joined([])).toBe("");
  });
});
