import React from "react";
import ReactDOM from "react-dom/client";
import "./Index.css"
import Layout from "./Layout";

document.documentElement.classList.add("dark");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <Layout />
  </React.StrictMode>,
);
