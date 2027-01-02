import "./bridge";
import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import Floating from "./Floating";
import "./styles.css";

const isFloating = window.location.hash === "#floating";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>{isFloating ? <Floating /> : <App />}</React.StrictMode>,
);
