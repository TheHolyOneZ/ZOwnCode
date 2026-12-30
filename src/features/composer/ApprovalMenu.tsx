import { Fence, ShieldCheck, Zap } from "lucide-react";
import { useEffect } from "react";
import {
  Menu,
  MenuCheckboxItem,
  MenuContent,
  MenuLabel,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
} from "@/components/ui/menu";
import { cn } from "@/lib/cn";
import type { ApprovalMode } from "@/lib/types";
import { useSafeBox } from "@/stores/safebox";

const APPROVAL: Record<ApprovalMode, { label: string; hint: string; icon: typeof ShieldCheck }> = {
  ask: { label: "Ask first", hint: "Approve every file change and command", icon: ShieldCheck },
  auto_edit: {
    label: "Auto-edit",
    hint: "Edit files freely, ask before commands",
    icon: ShieldCheck,
  },
  full_auto: { label: "Full auto", hint: "Run everything without asking", icon: Zap },
};

export function ApprovalMenu({
  value,
  unasked,
  title = "Approvals for this chat",
  onChange,
}: {
  value: ApprovalMode;
  title?: string;
  unasked?: string;
  onChange: (m: ApprovalMode) => void;
}) {
  const cur = APPROVAL[value];
  const Icon = cur.icon;
  const { possible, on, change, load } = useSafeBox();
  useEffect(() => void load(), [load]);
  const kept = possible && on;
  return (
    <Menu>
      <MenuTrigger asChild>
        <button
          type="button"
          aria-label={`Approvals: ${cur.label}`}
          title={cur.hint}
          className={cn(
            "flex h-7 shrink-0 items-center gap-1.5 rounded-ctl px-2 text-ui whitespace-nowrap transition-colors hover:bg-glass-2 hover:text-fg data-[state=open]:bg-glass-2",
            value === "full_auto" ? "text-amber" : "text-fg-3",
          )}
        >
          {kept && value === "full_auto" ? (
            <Fence className="size-3.5 shrink-0" strokeWidth={1.8} />
          ) : (
            <Icon className="size-3.5 shrink-0" strokeWidth={1.8} />
          )}
          <span className="hidden @[520px]:inline">{cur.label}</span>
        </button>
      </MenuTrigger>
      <MenuContent side="top" className="w-[270px]">
        <MenuLabel>{title}</MenuLabel>
        <MenuRadioGroup value={value} onValueChange={(v) => onChange(v as ApprovalMode)}>
          {(Object.keys(APPROVAL) as ApprovalMode[]).map((k) => (
            <MenuRadioItem key={k} value={k} className="h-auto items-start py-2">
              <div className="flex flex-col gap-0.5">
                <span className="text-fg">{APPROVAL[k].label}</span>
                <span className="text-2xs text-fg-3">
                  {k === "full_auto" && kept
                    ? "Run everything without asking, but only write in the project"
                    : APPROVAL[k].hint}
                </span>
              </div>
            </MenuRadioItem>
          ))}
        </MenuRadioGroup>
        {possible && (
          <MenuCheckboxItem
            checked={on}
            onCheckedChange={(v) => void change({ on: v })}
            onSelect={(e) => e.preventDefault()}
            className="mt-1 border-t border-line"
          >
            Full auto stays in the project
          </MenuCheckboxItem>
        )}
        {unasked && (
          <p className="mx-1 mt-1 border-t border-line px-1 pt-2 pb-1 text-2xs leading-relaxed text-amber">
            {unasked} has acted without asking. It decides itself when to ask, so check its own
            settings.
          </p>
        )}
      </MenuContent>
    </Menu>
  );
}
