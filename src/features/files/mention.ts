import { isInside, within } from "@/lib/paths";
import { IS_PANEL } from "@/lib/windows";
import { useFiles } from "@/stores/files";
import { useUi } from "@/stores/ui";
import { home, sendTo } from "@/stores/windows";
import { requestMention } from "../composer/insert";

export function mentionFiles(paths: string[], lines = "") {
  if (IS_PANEL) return sendTo(home(), { do: "mention", paths, lines });
  useUi.getState().setBigPanel(null);
  const { places } = useFiles.getState();
  const names = paths.map((path) => {
    const home = places.find((p) => p.kind === "project" && isInside(path, p.path));
    return (home && within(path, home.path).replaceAll("\\", "/")) || path;
  });
  requestAnimationFrame(() => requestMention(`${names.join(" @")}${lines}`));
}
