import { memo } from "react";
import { defaultRemarkPlugins, Streamdown } from "streamdown";
import { InlineCode } from "@/features/files/FileLink";
import { LinkText } from "@/features/files/LinkText";
import { cn } from "@/lib/cn";
import { codePlugin, codeThemes } from "@/lib/codePlugin";
import { literalTags } from "@/lib/literalTags";

const plugins = { code: codePlugin };
const WRITTEN = [...Object.values(defaultRemarkPlugins), literalTags];
const TYPED: typeof WRITTEN = [
  ...Object.values(defaultRemarkPlugins),
  [literalTags, { all: true }],
];
const COMPONENTS = { inlineCode: InlineCode, a: LinkText };
const LINKS = { enabled: false };
const CONTROLS = {
  code: { copy: true, download: false },
  table: { copy: true, download: false, fullscreen: false },
};

export const Markdown = memo(function Markdown({
  text,
  streaming = false,
  typed = false,
}: {
  text: string;
  streaming?: boolean;
  typed?: boolean;
}) {
  return (
    <Streamdown
      className={cn("prose-chat selectable", typed && "prose-typed")}
      plugins={plugins}
      remarkPlugins={typed ? TYPED : WRITTEN}
      shikiTheme={codeThemes}
      isAnimating={streaming}
      mode={streaming ? "streaming" : "static"}
      components={COMPONENTS}
      controls={CONTROLS}
      linkSafety={LINKS}
      lineNumbers={false}
    >
      {text}
    </Streamdown>
  );
});
