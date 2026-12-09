import "@fontsource-variable/manrope";
import "@fontsource-variable/urbanist";
import "./styles.css";
import React from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";

createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
