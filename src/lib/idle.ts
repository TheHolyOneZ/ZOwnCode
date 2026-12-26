import { isPointing } from "./calm";

type Job = () => void;

const BUSY_WAIT_MS = 40;

export function createIdle(wait: (run: Job, ms: number) => void, busy: () => boolean, most = 12) {
  const jobs = new Set<Job>();
  let planned = false;
  let skipped = 0;
  const plan = (ms: number) => {
    if (planned || jobs.size === 0) return;
    planned = true;
    wait(next, ms);
  };
  const next = () => {
    planned = false;
    if (busy() && skipped < most) {
      skipped++;
      plan(BUSY_WAIT_MS);
      return;
    }
    const [job] = jobs;
    if (!job) return;
    jobs.delete(job);
    try {
      job();
    } finally {
      if (jobs.size === 0) skipped = 0;
      plan(1);
    }
  };
  return (job: Job): (() => void) => {
    jobs.add(job);
    plan(0);
    return () => jobs.delete(job);
  };
}

export const whenIdle = createIdle((run, ms) => setTimeout(run, ms), isPointing);
