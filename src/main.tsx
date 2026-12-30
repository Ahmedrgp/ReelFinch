import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { ClipboardPrompt } from "./components/ClipboardPrompt";
import { TrayPopover } from "./components/TrayPopover";
import "./index.css";

const viewParam = new URLSearchParams(window.location.search).get("view");

const rootEl = document.getElementById("root");
if (rootEl) {
  ReactDOM.createRoot(rootEl).render(
    <React.StrictMode>
      {viewParam === "clipboard-prompt" ? (
        <ClipboardPrompt />
      ) : viewParam === "tray-popover" ? (
        <TrayPopover />
      ) : (
        <App />
      )}
    </React.StrictMode>
  );
}
