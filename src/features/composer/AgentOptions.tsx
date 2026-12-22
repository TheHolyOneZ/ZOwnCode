import { Check, ChevronDown, SlidersHorizontal } from "lucide-react";
import { useEffect } from "react";
import {
  Menu,
  MenuContent,
  MenuLabel,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
} from "@/components/ui/menu";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Switch } from "@/components/ui/switch";
import { currentChoice, modeOption } from "@/lib/agentOptions";
import type { AgentInfo, AgentOption } from "@/lib/types";
import { type Choices, choiceKey, useAgents } from "@/stores/agents";

export function useAgentChoices(agent?: AgentInfo, chatId?: string): Choices | undefined {
  const id = agent?.providerId;
  const chosen = useAgents((s) => (id ? s.choices[choiceKey(id, chatId)] : undefined));
  useEffect(() => {
    if (id) void useAgents.getState().loadChoices(id, chatId);
  }, [id, chatId]);
  return chosen;
}

function OptionMenu({
  option,
  value,
  onChange,
}: {
  option: AgentOption;
  value: string;
  onChange: (v: string) => void;
}) {
  const current = option.choices.find((c) => c.value === value);
  const groups = [...new Set(option.choices.map((c) => c.group ?? ""))];
  return (
    <Menu>
      <MenuTrigger asChild>
        <button
          type="button"
          aria-label={option.name}
          className="lit-2 flex h-7 max-w-[170px] min-w-0 items-center gap-1.5 rounded-ctl bg-glass-2 px-2 text-ui text-fg-2 transition-colors hover:text-fg"
        >
          <span className="truncate">{current?.name ?? value}</span>
          <ChevronDown className="size-3 shrink-0 text-fg-4" strokeWidth={2.2} />
        </button>
      </MenuTrigger>
      <MenuContent align="end" className="max-h-[320px] w-[260px] overflow-y-auto">
        <MenuRadioGroup value={value} onValueChange={onChange}>
          {groups.map((g) => (
            <div key={g}>
              {g && <MenuLabel>{g}</MenuLabel>}
              {option.choices
                .filter((c) => (c.group ?? "") === g)
                .map((c) => (
                  <MenuRadioItem key={c.value} value={c.value} className="h-auto min-h-8 py-1.5">
                    <span className="flex min-w-0 flex-col gap-0.5">
                      <span>{c.name}</span>
                      {c.description && (
                        <span className="text-2xs leading-snug text-fg-3">{c.description}</span>
                      )}
                    </span>
                  </MenuRadioItem>
                ))}
            </div>
          ))}
        </MenuRadioGroup>
      </MenuContent>
    </Menu>
  );
}

export function AgentOptionRows({
  options,
  chosen,
  onChange,
}: {
  options: AgentOption[];
  chosen?: Choices;
  onChange: (option: string, value: string) => void;
}) {
  return (
    <>
      {options.map((o) => {
        const value = currentChoice(o, chosen);
        return (
          <div key={o.id} className="flex min-h-9 items-center justify-between gap-4 py-1.5">
            <div className="min-w-0">
              <div className="text-ui text-fg-2">{o.name}</div>
              {o.description && (
                <div className="mt-0.5 text-2xs leading-snug text-fg-4">{o.description}</div>
              )}
            </div>
            {o.toggle ? (
              <Switch
                checked={value === "true"}
                onCheckedChange={(on) => onChange(o.id, String(on))}
                aria-label={o.name}
              />
            ) : (
              <OptionMenu option={o} value={value} onChange={(v) => onChange(o.id, v)} />
            )}
          </div>
        );
      })}
    </>
  );
}

export function AgentOptions({ agent, chatId }: { agent: AgentInfo; chatId?: string }) {
  const chosen = useAgentChoices(agent, chatId);
  const mode = modeOption(agent);
  const rest = agent.options.filter((o) => o !== mode);
  const modeValue = mode && currentChoice(mode, chosen);
  const label = mode?.choices.find((c) => c.value === modeValue)?.name;
  const change = (option: string, value: string) =>
    void useAgents.getState().choose(agent.providerId, option, value, chatId);
  if (agent.options.length === 0) return null;

  return (
    <Popover>
      <PopoverTrigger asChild>
        <button
          type="button"
          aria-label={label ? `${agent.name}: ${label}` : `${agent.name} options`}
          className="flex h-7 items-center gap-1.5 rounded-ctl px-2 text-ui text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg data-[state=open]:bg-glass-2 data-[state=open]:text-fg"
        >
          <SlidersHorizontal className="size-3.5" strokeWidth={1.8} />
          <span className="max-w-[130px] truncate">{label ?? "Options"}</span>
        </button>
      </PopoverTrigger>
      <PopoverContent side="top" align="start" className="w-[330px] p-1.5">
        {mode && (
          <div role="radiogroup" aria-label={mode.name} className="flex flex-col gap-px">
            {mode.choices.map((c) => {
              const on = c.value === modeValue;
              return (
                // biome-ignore lint/a11y/useSemanticElements: rich rows styled as a radio list
                <button
                  key={c.value}
                  type="button"
                  role="radio"
                  aria-checked={on}
                  onClick={() => change(mode.id, c.value)}
                  className={`flex items-start justify-between gap-3 rounded-ctl px-2.5 py-2 text-left transition-colors ${
                    on ? "bg-glass-2" : "hover:bg-glass"
                  }`}
                >
                  <span className="min-w-0">
                    <span className={`block text-ui ${on ? "text-fg" : "text-fg-2"}`}>
                      {c.name}
                    </span>
                    {c.description && (
                      <span className="mt-0.5 block text-2xs leading-relaxed text-fg-3">
                        {c.description}
                      </span>
                    )}
                  </span>
                  {on && <Check className="mt-0.5 size-3.5 shrink-0 text-iris" />}
                </button>
              );
            })}
          </div>
        )}
        {rest.length > 0 && (
          <div className={mode ? "mx-1.5 mt-1.5 border-t border-line px-1.5 pt-1.5" : "px-3 py-1"}>
            <AgentOptionRows options={rest} chosen={chosen} onChange={change} />
          </div>
        )}
      </PopoverContent>
    </Popover>
  );
}
