import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import OverlayApp from "./OverlayApp.svelte";
import ToastApp from "./ToastApp.svelte";
import { isOverlayRoute, isToastRoute } from "./lib/desktop";

const Root = isOverlayRoute()
  ? OverlayApp
  : isToastRoute()
    ? ToastApp
    : App;

mount(Root, {
  target: document.getElementById("app")!,
});
