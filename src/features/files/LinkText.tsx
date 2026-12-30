import { AppWindow, Copy, ExternalLink } from "lucide-react";
import type { ComponentProps } from "react";
import { ContextActions } from "@/components/ui/actions";
import { copy } from "@/lib/clipboard";
import { isWebLink, openLink } from "@/lib/openLink";
import { localAddress } from "@/lib/ownWidgets";
import { followLink } from "../page/show";
import { openFromChat } from "./FileLink";

const UNFINISHED = "streamdown:incomplete-link";

const inFolder = (href: string) => {
  const path = href.replace(/^file:\/\//i, "");
  try {
    return decodeURIComponent(path);
  } catch {
    return path;
  }
};

export function LinkText({ href, children }: ComponentProps<"a"> & { node?: unknown }) {
  if (!href || href === UNFINISHED || href.startsWith("#")) return <span>{children}</span>;
  const web = isWebLink(href);
  const open = () => (web ? followLink(href) : openFromChat(inFolder(href)));
  const here = web && !!localAddress(href);
  return (
    <ContextActions
      actions={() => [
        here && { label: "Show it here", icon: AppWindow, onSelect: open },
        {
          label: here ? "Open in your browser" : web ? "Open link" : "Open file",
          icon: ExternalLink,
          onSelect: here ? () => void openLink(href) : open,
        },
        {
          label: web ? "Copy link" : "Copy path",
          icon: Copy,
          onSelect: () => copy(web ? href : inFolder(href), web ? "Link copied" : "Path copied"),
        },
      ]}
    >
      <a
        href={href}
        title={web ? href : `Open ${inFolder(href)}`}
        rel="noreferrer"
        draggable={false}
        onClick={(e) => {
          e.preventDefault();
          open();
        }}
        onAuxClick={(e) => {
          e.preventDefault();
          if (e.button === 1) open();
        }}
      >
        {children}
      </a>
    </ContextActions>
  );
}
