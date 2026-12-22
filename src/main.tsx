import "@fontsource-variable/atkinson-hyperlegible-next";
import "@fontsource-variable/jetbrains-mono";
import "./styles/globals.css";

import { createRoot } from "react-dom/client";
import { App } from "./app/App";
import { isMac } from "./lib/platform";

if (isMac) document.documentElement.dataset.system = "mac";

createRoot(document.getElementById("root")!).render(<App />);
