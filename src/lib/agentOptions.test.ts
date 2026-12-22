import { describe, expect, it } from "vitest";
import { currentChoice, envPatch, nextAgentMode, parseEnv } from "./agentOptions";
import type { AgentInfo, AgentOption } from "./types";

const mode: AgentOption = {
  id: "mode",
  name: "Mode",
  category: "mode",
  toggle: false,
  value: "code",
  choices: [
    { value: "code", name: "Code" },
    { value: "plan", name: "Plan" },
  ],
};
const fast: AgentOption = { id: "fast", name: "Fast", toggle: true, value: "false", choices: [] };
const agent = { options: [fast, mode] } as unknown as AgentInfo;

describe("agent options", () => {
  it("falls back to the agent's value when a choice is gone", () => {
    expect(currentChoice(mode, { mode: "plan" })).toBe("plan");
    expect(currentChoice(mode, { mode: "removed" })).toBe("code");
    expect(currentChoice(fast, { fast: "true" })).toBe("true");
    expect(currentChoice(fast)).toBe("false");
  });

  it("steps through the agent's modes", () => {
    expect(nextAgentMode(agent, {})).toEqual(["mode", "plan"]);
    expect(nextAgentMode(agent, { mode: "plan" })).toEqual(["mode", "code"]);
    expect(nextAgentMode({ ...agent, options: [fast] }, {})).toBeNull();
  });

  it("reads environment lines", () => {
    expect(parseEnv("# note\nA=1\nB = x=y \nbad")).toEqual({ A: "1", B: "x=y" });
    expect(envPatch("KEEP=\nNEW=2\nEMPTY=", ["KEEP", "GONE"])).toEqual({ KEEP: null, NEW: "2" });
  });
});
