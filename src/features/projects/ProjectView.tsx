import { FolderX } from "lucide-react";
import { AnimatePresence } from "motion/react";
import * as m from "motion/react-m";
import { Suspense, useCallback, useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Page } from "@/components/ui/page";
import { Segmented } from "@/components/ui/segmented";
import { errorMessage, ipc } from "@/lib/ipc";
import { lazyView } from "@/lib/lazyView";
import { inTauri } from "@/lib/platform";
import type { Project, ProjectOverview } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { type ProjectTab, useUi } from "@/stores/ui";
import { Instructions } from "./Instructions";
import { LanguageBar } from "./LanguageBar";
import { Overview } from "./Overview";
import { ProjectHeader } from "./ProjectHeader";
import { Tools } from "./Tools";

const Workspace = lazyView(() => import("@/features/files/Workspace"), "Workspace");

function useOverview(id: string) {
  const [overview, setOverview] = useState<ProjectOverview | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(async () => {
    if (!inTauri) return;
    setLoading(true);
    try {
      setOverview(await ipc.projectOverview(id));
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setLoading(false);
    }
  }, [id]);
  useEffect(() => {
    setOverview(null);
    void load();
  }, [load]);
  useEffect(() => {
    const onFocus = () => void load();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [load]);
  return { overview, loading, error, reload: load };
}

function Missing({ project }: { project: Project }) {
  const remove = useChats((s) => s.removeProject);
  return (
    <div className="mt-6 flex max-w-[64ch] items-start gap-3.5 rounded-card bg-rose/8 p-4 shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--rose)_26%,transparent)]">
      <FolderX className="mt-0.5 size-5 shrink-0 text-rose" strokeWidth={1.7} />
      <div>
        <p className="text-ui font-medium text-fg">The folder isn't there anymore.</p>
        <p className="mt-1 text-ui leading-relaxed text-fg-3">
          Nothing exists at <span className="font-mono text-[12px]">{project.path}</span>. If it
          moved, add the new location as a project. Its chats stay in the sidebar either way.
        </p>
        <Button
          size="sm"
          variant="danger"
          className="mt-4"
          onClick={() => {
            useUi.getState().setView("chat");
            void remove(project.id);
          }}
        >
          Remove from ZOwnCode
        </Button>
      </div>
    </div>
  );
}

export function ProjectView() {
  const id = useUi((s) => s.projectId);
  const project = useChats((s) => s.projects.find((p) => p.id === id));
  if (!project) {
    return (
      <div className="grid h-full place-items-center text-ui text-fg-3">
        That project was removed.
      </div>
    );
  }
  return <Shown key={project.id} project={project} />;
}

function Shown({ project }: { project: Project }) {
  const touch = useChats((s) => s.touchProject);
  useEffect(() => touch(project.id), [touch, project.id]);
  const tab = useUi((s) => s.projectTab);
  const setTab = useUi((s) => s.setProjectTab);
  const { overview, loading, error, reload } = useOverview(project.id);

  return (
    <Page wide>
      <ProjectHeader project={project} files={overview?.files} />

      <div className="mt-6 flex flex-wrap items-center justify-between gap-x-8 gap-y-4">
        <Segmented<ProjectTab>
          value={tab}
          onChange={setTab}
          options={[
            { value: "overview", label: "Overview" },
            { value: "files", label: "Files" },
            { value: "instructions", label: "Instructions" },
            { value: "tools", label: "Tools" },
          ]}
        />
        {overview && overview.languages.length > 0 && (
          <div className="min-w-[220px] flex-1 sm:max-w-[320px]">
            <LanguageBar languages={overview.languages} />
          </div>
        )}
      </div>

      {error && <p className="mt-4 px-1 text-ui text-rose">{error}</p>}
      {overview && !overview.exists ? (
        <Missing project={project} />
      ) : (
        <AnimatePresence mode="wait" initial={false}>
          <m.div
            key={tab}
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.14 }}
            className="mt-5"
          >
            {tab === "overview" && (
              <Overview
                project={project}
                overview={overview}
                loading={loading}
                onRefresh={reload}
              />
            )}
            {tab === "files" && (
              <Suspense fallback={null}>
                <Workspace
                  start={project.path}
                  className="lit-2 h-[max(460px,calc(100vh-150px))] overflow-hidden rounded-card bg-well"
                />
              </Suspense>
            )}
            {tab === "instructions" && <Instructions project={project} overview={overview} />}
            {tab === "tools" && <Tools project={project} overview={overview ?? undefined} />}
          </m.div>
        </AnimatePresence>
      )}
    </Page>
  );
}
