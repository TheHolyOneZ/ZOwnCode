import { createCodePlugin } from "@streamdown/code";
import { codeThemes } from "./shikiTheme";
import { joinTokens, type Options, type Result } from "./tokens";

const plugin = createCodePlugin({ themes: codeThemes });

export const colour = (options: Omit<Options, "themes">) =>
  new Promise<Result>((done) => {
    const ready = ({ tokens, fg, bg, rootStyle }: Result) =>
      done({ tokens: tokens.map(joinTokens), fg, bg, rootStyle });
    const now = plugin.highlight({ ...options, themes: codeThemes }, ready);
    if (now) ready(now);
  });
