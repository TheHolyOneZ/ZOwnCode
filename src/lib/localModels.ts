import type { Fit, Hardware, Job, Place, StoreModel } from "./types";

const GIB = 1024 ** 3;

export function fileSize(bytes: number): string {
  if (bytes < 1e6) return `${Math.max(1, Math.round(bytes / 1e3))} KB`;
  if (bytes < 1e9) return `${Math.round(bytes / 1e6)} MB`;
  if (bytes < 99.5e9) return `${(bytes / 1e9).toFixed(1)} GB`;
  if (bytes < 1e12) return `${Math.round(bytes / 1e9)} GB`;
  return `${(bytes / 1e12).toFixed(1)} TB`;
}

export function memorySize(bytes: number): string {
  const gib = bytes / GIB;
  return gib < 10 ? `${(Math.round(gib * 2) / 2).toString()} GB` : `${Math.round(gib)} GB`;
}

export function ramSize(bytes: number): string {
  const step = bytes < 12 * GIB ? 2 : 4;
  return `${Math.ceil(bytes / GIB / step) * step} GB`;
}

export function machineLine(hw: Hardware): string {
  const ram = ramSize(hw.memory);
  const { gpu } = hw;
  if (!gpu) {
    return `This computer has no graphics card that can help, so models run on its ${ram} of RAM. Small ones work well.`;
  }
  if (gpu.shared) {
    return `Your ${gpu.name} shares the computer's ${ram} of memory. Smaller models answer fastest.`;
  }
  return `Your ${gpu.name} has ${memorySize(gpu.memory)} of memory. Models that fit in it answer fastest. Bigger ones also use your ${ram} of RAM and take longer.`;
}

export function fitLine(fit: Fit, hw: Hardware): string {
  if (fit === "too_big") return "Too big for this computer.";
  if (!hw.gpu) {
    return fit === "fast"
      ? "Small enough to run well on your processor."
      : "Runs on your processor, but answers come slowly.";
  }
  return fit === "fast"
    ? "Fits in your graphics memory, so it answers quickly."
    : "Bigger than your graphics memory. Part of it runs from RAM, so answers come slower.";
}

export function abilities(m: StoreModel): string {
  const list = [
    m.codes && "made for code",
    m.sees && "reads images",
    m.thinks && "thinks before answering",
    m.tools ? "uses tools" : "chat only, no tools",
  ].filter(Boolean) as string[];
  const text = list.join(", ");
  return text[0].toUpperCase() + text.slice(1);
}

export type Ability = "sees" | "thinks" | "codes" | "tools";
export type FitFilter = "fits" | "fast" | "all";

export function filterModels(
  models: StoreModel[],
  fit: FitFilter,
  wanted: ReadonlySet<Ability>,
): StoreModel[] {
  return models.filter(
    (m) =>
      (fit === "all" || (fit === "fast" ? m.fit === "fast" : m.fit !== "too_big")) &&
      [...wanted].every((w) => m[w]),
  );
}

export interface Pick {
  why: string;
  model: StoreModel;
}

const most = (list: StoreModel[], by: (m: StoreModel) => number): StoreModel | undefined =>
  list.reduce<StoreModel | undefined>((a, b) => (a && by(a) >= by(b) ? a : b), undefined);

export function picks(models: StoreModel[]): Pick[] {
  const able = models.filter((m) => m.tools && m.fit !== "too_big");
  const fast = able.filter((m) => m.fit === "fast");
  const taken = new Set<string>();
  const out: Pick[] = [];
  const add = (why: string, model: StoreModel | undefined) => {
    if (!model || taken.has(model.id)) return;
    taken.add(model.id);
    out.push({ why, model });
  };
  const free = (list: StoreModel[]) => list.filter((m) => !taken.has(m.id));
  const biggest = Math.max(0, ...fast.map((m) => m.download));
  const roomy = fast.filter((m) => !m.codes && m.download >= biggest * 0.45);
  add(
    "Best to start with",
    most(roomy, (m) => m.downloads),
  );
  add(
    "Quickest answers",
    most(
      free(fast).filter((m) => !m.codes && m.download >= 1.2e9 && m.download <= 4.2e9),
      (m) => m.downloads,
    ),
  );
  add(
    "For writing code",
    most(
      free(able).filter((m) => m.codes && m.download >= 3e9),
      (m) => m.trending,
    ),
  );
  add(
    "Smartest, but slower",
    most(
      free(able).filter((m) => m.fit === "slow" && !m.codes),
      (m) => m.trending,
    ),
  );
  return out;
}

export function timeLeft(job: Job): string | null {
  if (job.state !== "downloading" || job.speed < 50_000) return null;
  const secs = (job.total - job.done) / job.speed;
  if (secs < 60) return "less than a minute left";
  const min = Math.round(secs / 60);
  if (min < 90) return `about ${min} ${min === 1 ? "minute" : "minutes"} left`;
  return `about ${Math.round(min / 60)} hours left`;
}

export function bestPlace(places: Place[], needed: number, chosen?: string): Place | undefined {
  const fits = (p: Place) => p.free > needed + 2e9;
  const again = places.find((p) => p.folder === chosen);
  if (again && fits(again)) return again;
  return (
    places.find((p) => p.solid && !p.removable && fits(p)) ??
    places.find(fits) ??
    again ??
    places[0]
  );
}
