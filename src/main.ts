import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import { focusClicked } from "./lib/clickFocus";
import { markKeysInUse } from "./lib/keyFocus";
import { markLoadTimings, measureLoadCosts, startMark } from "./lib/perf/startMarks";

// Performance runs only: the page's scripts have loaded and run up to here.
startMark("page-main");

const target = document.getElementById("app");
if (!target) throw new Error("#app mount point missing from index.html");

// For as long as the page lives: a clicked control has the focus in every engine, and a
// choice's focus ring follows the keyboard.
focusClicked(document);
markKeysInUse(document);

const app = mount(App, { target });
startMark("page-mounted");
markLoadTimings();
measureLoadCosts();

export default app;
