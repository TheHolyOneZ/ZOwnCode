import { Bot, HardDrive, Plug } from "lucide-react";
import { BRANDS, type Brand } from "@/lib/brandPaths";
import { brandOfHost, brandOfModel, KIND_BRAND } from "@/lib/brands";
import { cn } from "@/lib/cn";
import type { ProviderKind } from "@/lib/types";
import { useAgent } from "@/stores/agents";
import { useChats } from "@/stores/chats";

const BOX = "size-4 shrink-0";

function Glyph({ brand, className }: { brand: Brand; className?: string }) {
  return (
    <svg
      viewBox="0 0 24 24"
      aria-hidden="true"
      fill="currentColor"
      fillRule="evenodd"
      className={cn(BOX, className)}
    >
      <path d={BRANDS[brand]} />
    </svg>
  );
}

export function AgentMark({
  icon,
  name,
  className,
}: {
  icon?: string;
  name?: string;
  className?: string;
}) {
  const url = icon && `url("data:image/svg+xml,${encodeURIComponent(icon)}")`;
  const letter = name?.trim()[0]?.toUpperCase();
  if (url)
    return (
      <span aria-hidden className={cn(BOX, "grid", className)}>
        <span className="bg-current" style={{ mask: `${url} center / contain no-repeat` }} />
      </span>
    );
  if (!letter) return <Bot className={cn(BOX, className)} strokeWidth={1.8} />;
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true" className={cn(BOX, className)}>
      <rect x="1.5" y="1.5" width="21" height="21" rx="5" fill="currentColor" opacity="0.22" />
      <text
        x="12"
        y="17"
        textAnchor="middle"
        fontSize="14"
        fontWeight="700"
        fill="currentColor"
        style={{ fontFamily: "var(--font-sans)" }}
      >
        {letter}
      </text>
    </svg>
  );
}

export function ProviderMark({
  kind,
  providerId,
  modelId,
  className,
}: {
  kind: ProviderKind;
  providerId?: string;
  modelId?: string;
  className?: string;
}) {
  const agent = useAgent(kind === "acp" ? providerId : undefined);
  const url = useChats((s) =>
    kind === "openai_compat" ? s.providers.find((p) => p.id === providerId)?.baseUrl : undefined,
  );
  if (kind === "acp")
    return <AgentMark icon={agent?.icon} name={agent?.name} className={className} />;
  const own = ["openai_compat", "ollama", "local"].includes(kind)
    ? brandOfModel(modelId)
    : undefined;
  const brand = own ?? KIND_BRAND[kind] ?? brandOfHost(url);
  if (!brand && kind === "local")
    return <HardDrive className={cn(BOX, className)} strokeWidth={1.8} />;
  if (!brand) return <Plug className={cn(BOX, className)} strokeWidth={1.8} />;
  return <Glyph brand={brand} className={className} />;
}

export const PROVIDER_LABEL: Record<ProviderKind, string> = {
  claude_code: "Claude plan",
  codex: "ChatGPT plan",
  anthropic: "Anthropic",
  openai: "OpenAI",
  gemini: "Google Gemini",
  openai_compat: "OpenAI-compatible",
  ollama: "Ollama (local)",
  acp: "Agent",
  local: "On this computer",
};
