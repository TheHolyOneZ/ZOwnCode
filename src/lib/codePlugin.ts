import { createCodePlugin } from "@streamdown/code";
import { dawnTheme, nocturneTheme } from "./shikiTheme";

export const codeThemes: [typeof dawnTheme, typeof nocturneTheme] = [dawnTheme, nocturneTheme];
export const codePlugin = createCodePlugin({ themes: codeThemes });
