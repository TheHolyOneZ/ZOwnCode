import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink } from "lucide-react";
import type { SearchResult } from "@/lib/types";

export function hostOf(url: string) {
  try {
    return new URL(url).hostname;
  } catch {
    return url;
  }
}

export function SearchResults({ results }: { results: SearchResult[] }) {
  return (
    <ul className="well overflow-hidden rounded-card">
      {results.map((r) => (
        <li key={r.url} className="border-b border-line last:border-0">
          <button
            type="button"
            title={r.url}
            onClick={() => openUrl(r.url).catch(() => {})}
            className="group/link block w-full px-3 py-2 text-left transition-colors hover:bg-glass"
          >
            <span className="flex items-baseline gap-2">
              <span className="min-w-0 truncate text-ui text-fg-2 group-hover/link:text-fg">
                {r.title || r.url}
              </span>
              <span className="shrink-0 text-2xs text-fg-4">
                {hostOf(r.url).replace(/^www\./, "")}
              </span>
              {r.date && <span className="shrink-0 text-2xs text-fg-4">{r.date}</span>}
              <ExternalLink className="ml-auto size-3 shrink-0 self-center text-fg-4 opacity-0 group-hover/link:opacity-100" />
            </span>
            {r.snippet && (
              <span className="mt-0.5 line-clamp-2 text-2xs leading-relaxed text-fg-3">
                {r.snippet}
              </span>
            )}
          </button>
        </li>
      ))}
    </ul>
  );
}
