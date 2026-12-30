import "@fontsource-variable/atkinson-hyperlegible-next";
import "@fontsource-variable/jetbrains-mono";
import "./styles/globals.css";

import { createRoot } from "react-dom/client";
import { App } from "./app/App";
import { PanelWindow } from "./app/PanelWindow";
import { isMac } from "./lib/platform";
import { IS_PANEL } from "./lib/windows";

if (isMac) document.documentElement.dataset.system = "mac";

createRoot(document.getElementById("root")!).render(IS_PANEL ? <PanelWindow /> : <App />);
