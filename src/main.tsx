import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/components.css";
import "./styles/shell.css";
import "./styles/workspacePanes.css";
import "./styles/editor.css";
import "./styles/screens.css";
import "./styles/plugins.css";
import "./styles/modals.css";
import { App } from "./App";
import { BrowserChrome } from "./components/shell/BrowserChrome";

const searchParams =
  typeof window !== "undefined" ? new URLSearchParams(window.location.search) : null;
const windowParam = searchParams?.get("window") ?? null;
const sessionParam = searchParams?.get("session") || "builtin-ao3";

const rootEl = document.getElementById("root");
if (rootEl) {
  createRoot(rootEl).render(
    <StrictMode>
      {windowParam === "browser" || windowParam === "ao3-browser" ? (
        <BrowserChrome sessionId={windowParam === "ao3-browser" ? "builtin-ao3" : sessionParam} />
      ) : (
        <App />
      )}
    </StrictMode>,
  );
}
