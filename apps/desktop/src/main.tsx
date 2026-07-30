import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { DesignSystemShowcase } from "./components/DesignSystemShowcase";
import { DesktopGateBoundary } from "./components/DesktopGateBoundary";
import { DesktopOnboarding } from "./components/DesktopOnboarding";
import { ThemeProvider } from "./theme/theme";
import "./index.css";

const designSystem =
  import.meta.env.DEV && window.location.hash === "#/__design-system";
const RootView = designSystem ? DesignSystemShowcase : App;

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ThemeProvider>
      <DesktopGateBoundary>
        {designSystem ? (
          <RootView />
        ) : (
          <DesktopOnboarding>
            <RootView />
          </DesktopOnboarding>
        )}
      </DesktopGateBoundary>
    </ThemeProvider>
  </React.StrictMode>,
);
