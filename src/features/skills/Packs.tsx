import { Check, Download, Loader2 } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { LIST, ROW, SectionHead } from "@/components/ui/page";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import type { SkillSource } from "@/lib/types";
import { emptyKit, useKits } from "@/stores/kits";
import { useSkills } from "@/stores/skills";

export interface Pack {
  id: string;
  name: string;
  blurb: string;
  langs: string[];
  sources: { repo: string; skills: string[] }[];
  instructions: string;
}

export const PACKS: Pack[] = [
  {
    id: "react-ts",
    name: "React + TypeScript",
    blurb: "React patterns, composition, view transitions, UI design and testing in the browser.",
    langs: ["TypeScript", "TSX", "JavaScript", "JSX"],
    sources: [
      {
        repo: "vercel-labs/agent-skills",
        skills: [
          "react-best-practices",
          "composition-patterns",
          "react-view-transitions",
          "web-design-guidelines",
        ],
      },
      { repo: "anthropics/skills", skills: ["frontend-design", "webapp-testing"] },
    ],
    instructions:
      "Write React components in TypeScript (.tsx) with typed props. Prefer function components and hooks, keep components small, and colocate styles with the component.",
  },
  {
    id: "motion",
    name: "Animation with GSAP and React Bits",
    blurb: "GSAP timelines, ScrollTrigger and React hooks, plus React Bits animated components.",
    langs: ["TypeScript", "TSX", "JavaScript", "JSX"],
    sources: [
      {
        repo: "greensock/gsap-skills",
        skills: [
          "gsap-core",
          "gsap-react",
          "gsap-timeline",
          "gsap-scrolltrigger",
          "gsap-performance",
        ],
      },
      { repo: "Philotheephilix/reactbits.dev-skill", skills: ["react-bits"] },
    ],
    instructions:
      "Use GSAP for timeline and scroll-driven animation (useGSAP in React, clean up on unmount). Reach for a React Bits component before hand-building an effect.",
  },
  {
    id: "react-native",
    name: "React Native",
    blurb: "Patterns and pitfalls for React Native apps.",
    langs: ["TypeScript", "TSX", "JavaScript"],
    sources: [{ repo: "vercel-labs/agent-skills", skills: ["react-native-skills"] }],
    instructions: "",
  },
  {
    id: "vercel",
    name: "Deploying on Vercel",
    blurb: "Deploy, tune and use the Vercel CLI.",
    langs: ["TypeScript", "JavaScript"],
    sources: [
      { repo: "vercel-labs/agent-skills", skills: ["deploy-to-vercel", "vercel-optimize"] },
    ],
    instructions: "",
  },
  {
    id: "mcp-agents",
    name: "MCP servers and agents",
    blurb: "Build MCP servers, call the Claude API and write new skills.",
    langs: ["Python", "TypeScript"],
    sources: [
      { repo: "anthropics/skills", skills: ["mcp-builder", "claude-api", "skill-creator"] },
    ],
    instructions: "",
  },
  {
    id: "documents",
    name: "Documents and office files",
    blurb: "Read and write PDF, Word, Excel and PowerPoint files.",
    langs: [],
    sources: [{ repo: "anthropics/skills", skills: ["pdf", "docx", "xlsx", "pptx"] }],
    instructions: "",
  },
];

export function suggestedPacks(languages: string[]): Pack[] {
  const have = new Set(languages.map((l) => l.toLowerCase()));
  return PACKS.filter(
    (p) => p.id !== "react-native" && p.langs.some((l) => have.has(l.toLowerCase())),
  ).slice(0, 2);
}

export async function installPack(pack: Pack): Promise<string | undefined> {
  const skillsStore = useSkills.getState();
  const ids: string[] = [];
  const missing: string[] = [];
  for (const src of pack.sources) {
    const have = useSkills.getState().skills;
    const wanted = src.skills.filter((n) => {
      const hit = have.find((s) => s.name === n);
      if (hit) ids.push(hit.id);
      return !hit;
    });
    if (wanted.length === 0) continue;
    const source: SkillSource = { kind: "github", value: src.repo };
    try {
      const found = await ipc.scanSkills(source);
      const picks = found.filter((c) => wanted.includes(c.name) && !c.problem);
      missing.push(...wanted.filter((n) => !picks.some((c) => c.name === n)));
      if (picks.length === 0) continue;
      const added = await skillsStore.install(
        source,
        picks.map((c) => c.dir),
      );
      for (const s of added) {
        ids.push(s.id);
        if (s.enabled) await useSkills.getState().setEnabled(s.id, false);
      }
    } catch (e) {
      toast.error(`${src.repo}: ${errorMessage(e)}`);
      missing.push(...wanted);
    }
  }
  if (ids.length === 0) return undefined;
  const existing = useKits.getState().kits.find((k) => k.name === pack.name);
  const kit = await useKits.getState().save({
    ...(existing ?? emptyKit()),
    name: pack.name,
    description: pack.blurb,
    skills: [...new Set([...(existing?.skills ?? []), ...ids])],
    instructions: existing?.instructions || pack.instructions,
  });
  if (missing.length > 0) toast.warning(`Not found: ${missing.join(", ")}`);
  return kit?.id;
}

export function PackGallery() {
  const kits = useKits((s) => s.kits);
  const [busy, setBusy] = useState<string | null>(null);
  const add = async (p: Pack) => {
    setBusy(p.id);
    try {
      if (await installPack(p)) toast.success(`${p.name} kit is ready. Attach it to a project.`);
    } finally {
      setBusy(null);
    }
  };
  return (
    <section className="mt-8">
      <SectionHead
        title="Ready-made kits"
        note="Downloads the skills from their authors on GitHub"
      />
      <ul className={LIST}>
        {PACKS.map((p) => {
          const added = kits.some((k) => k.name === p.name);
          return (
            <li key={p.id} className={cn(ROW, "flex items-center gap-5 px-4 py-2.5")}>
              <div className="min-w-0 flex-1">
                <div className="text-ui font-medium text-fg">{p.name}</div>
                <div className="mt-0.5 truncate text-2xs text-fg-3">{p.blurb}</div>
              </div>
              <span className="hidden max-w-[260px] shrink-0 truncate text-right font-mono text-[11px] text-fg-4 lg:block">
                {p.sources.map((s) => s.repo.split("/")[0]).join(", ")}
              </span>
              <Button
                size="sm"
                variant={added ? "ghost" : "secondary"}
                disabled={busy !== null}
                aria-label={`${added ? "Update" : "Add"} the ${p.name} kit`}
                onClick={() => void add(p)}
              >
                {busy === p.id ? (
                  <Loader2 className="animate-spin" />
                ) : added ? (
                  <Check />
                ) : (
                  <Download />
                )}
                {added ? "Update" : "Add"}
              </Button>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
