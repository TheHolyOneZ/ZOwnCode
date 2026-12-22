import type { AgentInfo, AgentOption } from "./types";

type Choices = Record<string, string>;

export const modeOption = (agent: AgentInfo): AgentOption | undefined =>
  agent.options.find((o) => o.category === "mode" && !o.toggle);

export function currentChoice(option: AgentOption, chosen?: Choices): string {
  const v = chosen?.[option.id];
  if (v === undefined) return option.value;
  if (option.toggle) return v === "true" ? "true" : "false";
  return option.choices.some((c) => c.value === v) ? v : option.value;
}

export function nextAgentMode(agent: AgentInfo, chosen?: Choices): [string, string] | null {
  const mode = modeOption(agent);
  if (!mode || mode.choices.length < 2) return null;
  const at = mode.choices.findIndex((c) => c.value === currentChoice(mode, chosen));
  return [mode.id, mode.choices[(at + 1) % mode.choices.length].value];
}

export const parseEnv = (text: string): Choices =>
  Object.fromEntries(
    text
      .split("\n")
      .map((l) => l.trim())
      .filter((l) => l && !l.startsWith("#") && l.includes("="))
      .map((l) => [l.slice(0, l.indexOf("=")).trim(), l.slice(l.indexOf("=") + 1).trim()]),
  );

export function envPatch(text: string, known: string[]): Record<string, string | null> {
  const out: Record<string, string | null> = {};
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const at = line.indexOf("=");
    const name = (at < 0 ? line : line.slice(0, at)).trim();
    const value = at < 0 ? "" : line.slice(at + 1).trim();
    if (!name) continue;
    if (value) out[name] = value;
    else if (known.includes(name)) out[name] = null;
  }
  return out;
}
