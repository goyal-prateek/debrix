import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { DesignSystemShowcase } from "./components/DesignSystemShowcase";
import { ThemeProvider } from "./theme/theme";
import "./index.css";

const RootView =
  import.meta.env.DEV && window.location.hash === "#/__design-system"
    ? DesignSystemShowcase
    : App;

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ThemeProvider>
      <RootView />
    </ThemeProvider>
  </React.StrictMode>,
);
