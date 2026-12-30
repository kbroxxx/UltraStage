import React from "react";
import ReactDOM from "react-dom/client";
import PlayerOverlay from "./PlayerOverlay";
import "./player.css";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <PlayerOverlay />
  </React.StrictMode>
);
