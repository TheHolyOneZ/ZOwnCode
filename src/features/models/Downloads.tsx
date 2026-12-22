import { Pause, Play, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Tip } from "@/components/ui/tooltip";
import { fileSize, timeLeft } from "@/lib/localModels";
import type { Job } from "@/lib/types";
import { useLocal } from "@/stores/local";

function line(job: Job): string {
  switch (job.state) {
    case "waiting":
      return "Waiting for its turn";
    case "engine":
      return job.total > 0
        ? `Getting the engine first, ${fileSize(job.done)} of ${fileSize(job.total)}`
        : "Getting the engine first";
    case "paused":
      return `Paused at ${fileSize(job.done)} of ${fileSize(job.total)}`;
    case "failed":
      return job.error ?? "The download stopped.";
    case "downloading": {
      const left = timeLeft(job);
      const speed = job.speed > 50_000 ? `, ${fileSize(job.speed)} per second` : "";
      return `${fileSize(job.done)} of ${fileSize(job.total)}${speed}${left ? `, ${left}` : ""}`;
    }
  }
}

export function Downloads() {
  const jobs = useLocal((s) => s.jobs);
  const { pause, resume, cancel } = useLocal.getState();
  if (jobs.length === 0) return null;
  return (
    <section aria-label="Downloads" className="lit mt-6 rounded-card bg-glass">
      {jobs.map((j) => {
        const still = j.state === "paused" || j.state === "failed";
        const share = j.total > 0 ? j.done / j.total : 0;
        return (
          <div key={j.id} className="border-b border-line px-4 py-3 last:border-b-0">
            <div className="flex items-center gap-3">
              <div className="min-w-0 flex-1">
                <p className="truncate text-ui font-medium text-fg">{j.label}</p>
                <p
                  className={`mt-0.5 text-2xs tabular-nums ${j.state === "failed" ? "text-rose" : "text-fg-3"}`}
                >
                  {line(j)}
                </p>
              </div>
              {still ? (
                <Button variant="secondary" size="sm" onClick={() => resume(j.id)}>
                  <Play /> {j.state === "failed" ? "Try again" : "Continue"}
                </Button>
              ) : (
                <Tip label="Pause">
                  <Button size="icon" onClick={() => pause(j.id)} aria-label={`Pause ${j.label}`}>
                    <Pause />
                  </Button>
                </Tip>
              )}
              <Tip label="Cancel and delete what was downloaded">
                <Button size="icon" onClick={() => cancel(j.id)} aria-label={`Cancel ${j.label}`}>
                  <X />
                </Button>
              </Tip>
            </div>
            <span className="mt-2.5 block h-1 overflow-hidden rounded-full bg-glass-2">
              <span
                className={`block h-full rounded-full transition-[width] duration-300 ${still ? "bg-fg-4" : "bg-iris"}`}
                style={{ width: `${Math.max(1, share * 100)}%` }}
              />
            </span>
          </div>
        );
      })}
    </section>
  );
}
