import type { PlanAccount } from "./types";

export function behind(accounts: PlanAccount[]): PlanAccount | undefined {
  return accounts.find((a) => a.status.newer && a.status.connected && a.status.signedIn);
}

export function joined(names: string[]): string {
  const last = names[names.length - 1] ?? "";
  return names.length < 2 ? last : `${names.slice(0, -1).join(", ")} and ${last}`;
}
