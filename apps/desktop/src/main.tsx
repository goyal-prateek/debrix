import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { DesignSystemShowcase } from "./components/DesignSystemShowcase";
import { DesktopStartupBoundary } from "./components/DesktopStartupBoundary";
import { DesktopOnboarding } from "./components/DesktopOnboarding";
import { ThemeProvider } from "./theme/theme";
import "./index.css";

const designSystem =
  import.meta.env.DEV && window.location.hash === "#/__design-system";
const RootView = designSystem ? DesignSystemShowcase : App;

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ThemeProvider>
      <DesktopStartupBoundary>
        {designSystem ? (
          <RootView />
        ) : (
          <DesktopOnboarding>
            <RootView />
          </DesktopOnboarding>
        )}
      </DesktopStartupBoundary>
    </ThemeProvider>
  </React.StrictMode>,
);
