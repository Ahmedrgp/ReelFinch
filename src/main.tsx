import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { ClipboardPrompt } from "./components/ClipboardPrompt";
import "./index.css";

const isClipboardPrompt =
  new URLSearchParams(window.location.search).get("view") === "clipboard-prompt";

const rootEl = document.getElementById("root");
if (rootEl) {
  ReactDOM.createRoot(rootEl).render(
    <React.StrictMode>
      {isClipboardPrompt ? <ClipboardPrompt /> : <App />}
    </React.StrictMode>
  );
}
