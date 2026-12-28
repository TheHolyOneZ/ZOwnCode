import { isInside, within } from "@/lib/paths";
import { useFiles } from "@/stores/files";
import { useUi } from "@/stores/ui";
import { requestMention } from "../composer/Mentions";

export function mentionFiles(paths: string[], lines = "") {
  useUi.getState().setBigPanel(null);
  const { places } = useFiles.getState();
  const names = paths.map((path) => {
    const home = places.find((p) => p.kind === "project" && isInside(path, p.path));
    return (home && within(path, home.path).replaceAll("\\", "/")) || path;
  });
  requestAnimationFrame(() => requestMention(`${names.join(" @")}${lines}`));
}
