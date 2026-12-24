import { useEffect, useLayoutEffect } from "react";
import { inTauri } from "@/lib/platform";
import { applyTheme } from "@/lib/themes";
import { useTheme, useUi } from "@/stores/ui";

const RADII = {
  sharp: ["2px", "3px", "3px"],
  soft: ["6px", "8px", "10px"],
  round: ["9px", "12px", "16px"],
} as const;

const quoted = (font: string) => `"${font.replaceAll('"', "").trim()}"`;

export function useLook() {
  const theme = useTheme();
  const { effects, corners, zoom, chatText, uiFont, codeFont } = useUi();
  useLayoutEffect(() => applyTheme(theme), [theme]);
  useLayoutEffect(() => {
    document.documentElement.dataset.effects = effects;
  }, [effects]);
  useLayoutEffect(() => {
    const { style } = document.documentElement;
    const [ctl, card, panel] = RADII[corners] ?? RADII.soft;
    style.setProperty("--r-ctl", ctl);
    style.setProperty("--r-card", card);
    style.setProperty("--r-panel", panel);
  }, [corners]);
  useLayoutEffect(() => {
    const { style } = document.documentElement;
    style.setProperty("--chat-text", `${chatText}px`);
    if (uiFont.trim()) style.setProperty("--ui-font", quoted(uiFont));
    else style.removeProperty("--ui-font");
    if (codeFont.trim()) style.setProperty("--code-font", quoted(codeFont));
    else style.removeProperty("--code-font");
  }, [chatText, uiFont, codeFont]);
  useEffect(() => {
    if (!inTauri) return;
    void import("@tauri-apps/api/webview")
      .then(({ getCurrentWebview }) => getCurrentWebview().setZoom(zoom))
      .catch((e) => console.error("zoom failed", e));
  }, [zoom]);
  return theme;
}
