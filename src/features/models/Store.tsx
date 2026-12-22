import { Check, ChevronDown, Search, X } from "lucide-react";
import { useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger } from "@/components/ui/menu";
import { ProviderMark } from "@/features/composer/ProviderMark";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import {
  type Ability,
  abilities,
  type FitFilter,
  fileSize,
  filterModels,
  picks,
} from "@/lib/localModels";
import { inTauri } from "@/lib/platform";
import type { Hardware, StoreModel, StoreSort } from "@/lib/types";
import { useLocal } from "@/stores/local";
import { FIT_LABEL, FitBar } from "./FitBar";

const SORTS: Record<StoreSort, string> = {
  trending: "Popular right now",
  downloads: "Most downloaded",
  newest: "Newest first",
};
const FITS: Record<FitFilter, string> = {
  fits: "Runs on this computer",
  fast: "Only fast ones",
  all: "Every size",
};
const CAN: [Ability, string][] = [
  ["tools", "Uses tools"],
  ["codes", "Code"],
  ["sees", "Reads images"],
  ["thinks", "Thinks"],
];
const PAGE = 30;

interface Found {
  key: string;
  models: StoreModel[];
  error?: string;
}

const cache = new Map<string, StoreModel[]>();

function useSearch(query: string, sort: StoreSort, everyone: boolean) {
  const [found, setFound] = useState<Found | null>(null);
  const [again, setAgain] = useState(0);
  const text = query.trim().toLowerCase();
  const key = `${sort}|${everyone}|${text}`;
  // biome-ignore lint/correctness/useExhaustiveDependencies: "again" asks once more after an error
  useEffect(() => {
    if (!inTauri) return;
    const known = cache.get(key);
    if (known) {
      setFound({ key, models: known });
      return;
    }
    let live = true;
    const timer = setTimeout(
      () => {
        ipc
          .storeSearch(text, sort, everyone)
          .then((models) => {
            cache.set(key, models);
            if (live) setFound({ key, models });
          })
          .catch((e) => live && setFound({ key, models: [], error: errorMessage(e) }));
      },
      text ? 350 : 0,
    );
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [key, again]);
  return {
    models: found?.models,
    error: found?.key === key ? found.error : undefined,
    busy: found?.key !== key,
    retry: () => {
      setFound(null);
      setAgain((n) => n + 1);
    },
  };
}

export function Store({ onOpen }: { onOpen: (m: StoreModel) => void }) {
  const hw = useLocal((s) => s.overview?.hardware);
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<StoreSort>("trending");
  const [fit, setFit] = useState<FitFilter>("fits");
  const [can, setCan] = useState<ReadonlySet<Ability>>(new Set(["tools"]));
  const [everyone, setEveryone] = useState(false);
  const [shown, setShown] = useState(PAGE);
  const input = useRef<HTMLInputElement>(null);
  const { models, error, busy, retry } = useSearch(query, sort, everyone);
  const list = useDeferredValue(
    useMemo(() => filterModels(models ?? [], fit, can), [models, fit, can]),
  );
  const top = useMemo(
    () => (query.trim() || everyone || sort !== "trending" ? [] : picks(models ?? [])),
    [models, query, everyone, sort],
  );
  const hidden = (models?.length ?? 0) - list.length;

  const flip = (a: Ability) => {
    const next = new Set(can);
    if (!next.delete(a)) next.add(a);
    setCan(next);
    setShown(PAGE);
  };

  return (
    <>
      {hw && top.length > 0 && (
        <section className="mt-6">
          <div className="mb-2 flex items-baseline justify-between gap-4">
            <h2 className="text-ui font-medium text-fg">Good choices for this computer</h2>
            {hw.gpu && !hw.gpu.shared && (
              <span className="text-2xs text-fg-3">
                The line on each bar is where your graphics memory ends
              </span>
            )}
          </div>
          <ul className="lit overflow-hidden rounded-card bg-glass">
            {top.map(({ why, model }) => (
              <Row key={model.id} model={model} hw={hw} why={why} onOpen={onOpen} />
            ))}
          </ul>
        </section>
      )}

      <section className="mt-7">
        <div className="flex gap-2">
          <label className="well flex h-9 min-w-0 flex-1 items-center gap-2.5 rounded-card px-3 focus-within:shadow-[inset_0_0_0_1px_var(--line-3)]">
            <Search className="size-4 shrink-0 text-fg-4" strokeWidth={1.8} />
            <input
              ref={input}
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                setShown(PAGE);
              }}
              placeholder="Search all models, for example qwen or gemma"
              aria-label="Search models"
              className="min-w-0 flex-1 bg-transparent text-ui text-fg outline-none placeholder:text-fg-4"
            />
            {query && (
              <button
                type="button"
                aria-label="Clear search"
                onClick={() => {
                  setQuery("");
                  input.current?.focus();
                }}
                className="grid size-5 place-items-center rounded-[4px] text-fg-4 hover:text-fg"
              >
                <X className="size-3.5" />
              </button>
            )}
          </label>
          <Menu>
            <MenuTrigger asChild>
              <Button variant="secondary" size="lg" className="rounded-card px-3">
                {SORTS[sort]} <ChevronDown className="size-3.5!" />
              </Button>
            </MenuTrigger>
            <MenuContent align="end" className="min-w-[230px]">
              {(Object.keys(SORTS) as StoreSort[]).map((s) => (
                <MenuItem key={s} onSelect={() => setSort(s)}>
                  {SORTS[s]}
                  {s === sort && <Check className="ml-auto" />}
                </MenuItem>
              ))}
              <MenuSeparator />
              <MenuItem onSelect={() => setEveryone(!everyone)}>
                Include uploads by anyone
                {everyone && <Check className="ml-auto" />}
              </MenuItem>
            </MenuContent>
          </Menu>
        </div>

        <div className="mt-2.5 flex flex-wrap items-center gap-1">
          <Menu>
            <MenuTrigger asChild>
              <button type="button" className={cn(chip, "bg-glass-2 text-fg")}>
                {FITS[fit]} <ChevronDown className="size-3.5" />
              </button>
            </MenuTrigger>
            <MenuContent align="start" className="min-w-[200px]">
              {(Object.keys(FITS) as FitFilter[]).map((f) => (
                <MenuItem key={f} onSelect={() => setFit(f)}>
                  {FITS[f]}
                  {f === fit && <Check className="ml-auto" />}
                </MenuItem>
              ))}
            </MenuContent>
          </Menu>
          {CAN.map(([a, label]) => (
            <button
              key={a}
              type="button"
              aria-pressed={can.has(a)}
              onClick={() => flip(a)}
              className={cn(
                chip,
                can.has(a) ? "bg-glass-2 text-fg" : "text-fg-3 hover:bg-glass hover:text-fg",
              )}
            >
              {can.has(a) && <Check className="size-3.5 text-iris" strokeWidth={2.4} />}
              {label}
            </button>
          ))}
        </div>

        {everyone && (
          <p className="mt-3 text-2xs leading-relaxed text-amber">
            Anyone can upload here. Some of these models have their safety training removed or are
            made badly, so check who made one before you install it.
          </p>
        )}

        {error ? (
          <div className="mt-8 flex items-center gap-3">
            <p className="text-ui text-fg-2">{error}</p>
            <Button variant="secondary" size="sm" onClick={retry}>
              Try again
            </Button>
          </div>
        ) : !models || !hw ? (
          <Loading />
        ) : (
          <>
            <ul
              className={cn(
                "lit mt-3 overflow-hidden rounded-card bg-glass transition-opacity duration-150 empty:hidden",
                busy && "opacity-50",
              )}
            >
              {list.slice(0, shown).map((m) => (
                <Row key={m.id} model={m} hw={hw} onOpen={onOpen} />
              ))}
            </ul>
            {list.length === 0 && !busy && (
              <p className="mt-8 text-ui text-fg-2">
                {hidden > 0
                  ? `${hidden} ${hidden === 1 ? "model matches" : "models match"} your search, but not your filters.`
                  : "No model has that name. Try a shorter word."}
                {hidden > 0 && (
                  <button
                    type="button"
                    onClick={() => {
                      setFit("all");
                      setCan(new Set());
                    }}
                    className="ml-2 text-iris hover:underline"
                  >
                    Clear filters
                  </button>
                )}
              </p>
            )}
            {list.length > shown && (
              <Button
                variant="secondary"
                size="sm"
                className="mt-3"
                onClick={() => setShown(shown + PAGE)}
              >
                Show more
              </Button>
            )}
            <p className="mt-4 text-2xs text-fg-4">
              Models come from Hugging Face.{" "}
              {everyone ? "" : "You see uploads by well-known makers."}
            </p>
          </>
        )}
      </section>
    </>
  );
}

const chip = "flex h-[26px] items-center gap-1.5 rounded-[5px] px-2 text-ui transition-colors";

function Loading() {
  return (
    <div className="lit mt-3 rounded-card bg-glass" role="status" aria-label="Loading models">
      {[72, 54, 64, 48, 60].map((w) => (
        <div
          key={w}
          className="flex h-[58px] items-center gap-3.5 border-b border-line px-4 last:border-b-0"
        >
          <span className="size-7 rounded-ctl bg-glass-2" />
          <span className="h-2.5 rounded-[3px] bg-glass-2" style={{ width: `${w * 3}px` }} />
        </div>
      ))}
    </div>
  );
}

function Row({
  model,
  hw,
  why,
  onOpen,
}: {
  model: StoreModel;
  hw: Hardware;
  why?: string;
  onOpen: (m: StoreModel) => void;
}) {
  const installed = useLocal((s) => s.overview?.models.some((m) => m.model.repo === model.id));
  const coming = useLocal((s) => s.jobs.some((j) => j.repo === model.id));
  return (
    <li className="border-b border-line last:border-b-0">
      <button
        type="button"
        onClick={() => onOpen(model)}
        className="group grid w-full grid-cols-[28px_minmax(0,1fr)_132px_64px_76px] items-center gap-x-3.5 px-4 py-2.5 text-left transition-colors hover:bg-glass"
      >
        <ProviderMark
          kind="local"
          modelId={model.name}
          className="size-7 rounded-ctl bg-glass-2 p-1.5"
        />
        <span className="min-w-0">
          <span className="flex min-w-0 items-baseline gap-2">
            <span className="truncate text-ui font-medium text-fg">{model.name}</span>
            {why && <span className="shrink-0 text-2xs text-iris">{why}</span>}
          </span>
          <span className="mt-0.5 block truncate text-2xs text-fg-3">{abilities(model)}</span>
        </span>
        <span>
          <FitBar needs={model.needs} fit={model.fit} hw={hw} />
          <span className="mt-1.5 block text-2xs text-fg-3">{FIT_LABEL[model.fit]}</span>
        </span>
        <span className="text-right text-2xs text-fg-2 tabular-nums">
          {fileSize(model.download)}
        </span>
        <span className="text-right">
          {installed || coming ? (
            <span className="text-2xs text-fg-3">{installed ? "Installed" : "Coming"}</span>
          ) : (
            <span className="lit-2 inline-flex h-7 items-center rounded-ctl bg-glass px-2.5 text-ui font-medium text-fg transition-colors group-hover:bg-glass-2">
              Install
            </span>
          )}
        </span>
      </button>
    </li>
  );
}
