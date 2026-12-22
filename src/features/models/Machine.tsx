import { ChevronDown, Loader2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { cn } from "@/lib/cn";
import { machineLine, memorySize, ramSize } from "@/lib/localModels";
import type { Backend, Hardware } from "@/lib/types";
import { useLocal } from "@/stores/local";

const BACKEND: Record<Backend, { name: string; about: (hw: Hardware) => string }> = {
  vulkan: {
    name: "Graphics card (Vulkan)",
    about: (hw) =>
      hw.gpu?.maker === "amd"
        ? "Works with your Radeon right away. You don't need to install ROCm."
        : "Works right away, nothing else to install.",
  },
  cuda: {
    name: "Graphics card (CUDA)",
    about: () => "Often faster on NVIDIA cards. Downloads about 800 MB more.",
  },
  rocm: {
    name: "Graphics card (ROCm)",
    about: () => "AMD's own way, for newer Radeon cards. Downloads about 460 MB.",
  },
  metal: { name: "Graphics (Metal)", about: () => "Built into your Mac." },
  cpu: {
    name: "Processor only",
    about: () => "Slow. For when the graphics card makes trouble.",
  },
};

export function Machine() {
  const o = useLocal((s) => s.overview);
  const working = useLocal((s) => s.working === "engine");
  const { setBackend, updateEngine } = useLocal.getState();
  if (!o) return <p className="mt-2 h-11 text-ui text-fg-3">Looking at this computer…</p>;
  const hw = o.hardware;
  const facts: [string, string][] = [
    ["Graphics", hw.gpu ? hw.gpu.name : "None that can help"],
    ...(hw.gpu && !hw.gpu.shared
      ? ([["Graphics memory", memorySize(hw.gpu.memory)]] as [string, string][])
      : []),
    ["Processor", hw.cpu],
    ["Memory", ramSize(hw.memory)],
  ];
  return (
    <div className="mt-2 flex items-start justify-between gap-6">
      <p className="max-w-[64ch] text-ui leading-relaxed text-fg-2">{machineLine(hw)}</p>
      <Popover>
        <PopoverTrigger asChild>
          <Button variant="secondary" size="sm" className="shrink-0">
            This computer <ChevronDown />
          </Button>
        </PopoverTrigger>
        <PopoverContent align="end" side="bottom" className="w-[340px] gap-4 p-4">
          <dl className="flex flex-col gap-1.5">
            {facts.map(([k, v]) => (
              <div key={k} className="flex justify-between gap-4 text-2xs">
                <dt className="text-fg-3">{k}</dt>
                <dd className="text-right text-fg">{v}</dd>
              </div>
            ))}
          </dl>
          {o.backends.length > 0 ? (
            <div className="border-t border-line pt-3">
              <h3 className="mb-1.5 text-ui text-fg-2">Models run on</h3>
              <div
                role="radiogroup"
                aria-label="Models run on"
                className="-mx-1.5 flex flex-col gap-0.5"
              >
                {o.backends.map((b) => {
                  const on = b === o.backend;
                  return (
                    // biome-ignore lint/a11y/useSemanticElements: a button styled as a radio row
                    <button
                      key={b}
                      type="button"
                      role="radio"
                      aria-checked={on}
                      disabled={working}
                      onClick={() => !on && void setBackend(b)}
                      className={cn(
                        "flex gap-2.5 rounded-ctl px-1.5 py-1.5 text-left transition-colors hover:bg-glass-2 disabled:opacity-60",
                      )}
                    >
                      <span
                        className={cn(
                          "mt-[3px] size-3 shrink-0 rounded-full",
                          on
                            ? "shadow-[inset_0_0_0_3.5px_var(--iris)]"
                            : "shadow-[inset_0_0_0_1.5px_var(--line-3)]",
                        )}
                      />
                      <span className="min-w-0">
                        <span className="block text-ui text-fg">{BACKEND[b].name}</span>
                        <span className="block text-2xs text-fg-3">{BACKEND[b].about(hw)}</span>
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>
          ) : (
            <p className="border-t border-line pt-3 text-2xs leading-relaxed text-fg-3">
              Local models here need a Mac with an Apple chip. On this Mac you can use Ollama
              instead.
            </p>
          )}
          {o.backends.length > 0 && (
            <div className="flex items-center justify-between gap-3 border-t border-line pt-3">
              <p className="text-2xs text-fg-3">
                {o.engine
                  ? `Engine llama.cpp ${o.engine}`
                  : "The engine comes with your first model."}
              </p>
              {o.engine && (
                <Button size="sm" disabled={working} onClick={() => void updateEngine()}>
                  {working && <Loader2 className="animate-spin" />} Check for updates
                </Button>
              )}
            </div>
          )}
        </PopoverContent>
      </Popover>
    </div>
  );
}
