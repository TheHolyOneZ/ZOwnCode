import { describe, expect, it } from "vitest";
import {
  abilities,
  bestPlace,
  fileSize,
  filterModels,
  machineLine,
  memorySize,
  picks,
  ramSize,
  timeLeft,
} from "./localModels";
import type { Hardware, Job, Place, StoreModel } from "./types";

const model = (name: string, gb: number, over: Partial<StoreModel> = {}): StoreModel => ({
  id: `me/${name}`,
  name,
  maker: "me",
  sizeLabel: "",
  download: gb * 1e9,
  needs: gb * 1e9 + 1.4e9,
  maxContext: 262_144,
  downloads: 1,
  trending: 1,
  updated: "",
  sees: false,
  thinks: true,
  tools: true,
  codes: false,
  license: "",
  fit: gb < 9 ? "fast" : gb < 28 ? "slow" : "too_big",
  ...over,
});

const place = (folder: string, free: number, over: Partial<Place> = {}): Place => ({
  name: folder,
  folder,
  free: free * 1e9,
  total: 1e12,
  solid: true,
  removable: false,
  system: false,
  ...over,
});

const pc: Hardware = {
  cpu: "AMD Ryzen 7 5700X",
  threads: 16,
  memory: 33_559_162_880,
  room: 11_581_312_205,
  gpu: { name: "Radeon RX 6700 XT", maker: "amd", memory: 12_868_124_672, shared: false },
};

describe("sizes", () => {
  it("reads like the label on the box", () => {
    expect(memorySize(12_868_124_672)).toBe("12 GB");
    expect(ramSize(33_559_162_880)).toBe("32 GB");
    expect(ramSize(8_200_000_000)).toBe("8 GB");
    expect(fileSize(532_000_000)).toBe("532 MB");
    expect(fileSize(6_700_000_000)).toBe("6.7 GB");
    expect(fileSize(1_999_007_141_888)).toBe("2.0 TB");
  });

  it("explains the computer in one line", () => {
    expect(machineLine(pc)).toContain("Your Radeon RX 6700 XT has 12 GB of memory.");
    expect(machineLine({ ...pc, gpu: undefined })).toContain("32 GB of RAM");
  });
});

describe("picks", () => {
  const all = [
    model("Middle", 5.5, { downloads: 900 }),
    model("Large", 8.5, { downloads: 500 }),
    model("Small", 2.4, { downloads: 2000 }),
    model("Tiny", 0.5, { downloads: 9000 }),
    model("Coder", 18, { codes: true, trending: 5 }),
    model("Wise", 21, { trending: 80 }),
    model("Huge", 200, { trending: 100, downloads: 99_999 }),
    model("Talker", 6, { tools: false, downloads: 50_000 }),
  ];

  it("gives one model for each need", () => {
    expect(picks(all).map((p) => [p.why, p.model.name])).toEqual([
      ["Best to start with", "Middle"],
      ["Quickest answers", "Small"],
      ["For writing code", "Coder"],
      ["Smartest, but slower", "Wise"],
    ]);
    expect(picks([])).toEqual([]);
  });

  it("filters by what fits and what a model can do", () => {
    const names = (l: StoreModel[]) => l.map((m) => m.name);
    expect(names(filterModels(all, "fits", new Set()))).not.toContain("Huge");
    expect(names(filterModels(all, "fast", new Set(["tools"])))).toEqual([
      "Middle",
      "Large",
      "Small",
      "Tiny",
    ]);
    expect(names(filterModels(all, "all", new Set(["codes"])))).toEqual(["Coder"]);
    expect(abilities(all[7])).toBe("Thinks before answering, chat only, no tools");
  });
});

describe("where a model goes", () => {
  it("prefers the last choice, then a roomy fast disk", () => {
    const places = [place("usb", 900, { removable: true }), place("two", 300), place("home", 6)];
    expect(bestPlace(places, 7e9)?.folder).toBe("two");
    expect(bestPlace(places, 7e9, "home")?.folder).toBe("two");
    expect(bestPlace(places, 3e9, "home")?.folder).toBe("home");
    expect(bestPlace([], 1)).toBeUndefined();
  });

  it("says how long a download still takes", () => {
    const job = { state: "downloading", done: 1e9, total: 4e9, speed: 25e6 } as Job;
    expect(timeLeft(job)).toBe("about 2 minutes left");
    expect(timeLeft({ ...job, speed: 0 })).toBeNull();
    expect(timeLeft({ ...job, state: "paused" })).toBeNull();
  });
});
