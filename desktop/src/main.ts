import { mount } from "svelte";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./style.css";

const target = document.getElementById("app")!;

// Both windows own their context menus. Let table, plot and gauge handlers
// receive the event, including when it was opened from the keyboard.
document.addEventListener("contextmenu",event=>event.preventDefault(),true);

// WebView2 steps a focused number input on wheel. Keep the draft and focus
// intact, and let only the containing panel move.
function scrollPanel(event:Event) {
  if(!(event instanceof WheelEvent))return;
  const field=document.activeElement;
  if(!field || field!==event.currentTarget || event.ctrlKey)return;
  event.preventDefault();
  for(let panel=field.parentElement;panel;panel=panel.parentElement){
    if(panel.scrollHeight>panel.clientHeight && /auto|scroll/.test(getComputedStyle(panel).overflowY)){
      const before=panel.scrollTop;
      panel.scrollTop+=event.deltaY;
      if(panel.scrollTop!==before)break;
    }
    if(panel instanceof HTMLDialogElement)break;
  }
}
target.addEventListener("focusin",({target})=>{
  if(target instanceof HTMLSelectElement || target instanceof HTMLInputElement && target.type==="number")target.addEventListener("wheel",scrollPanel);
});

if (getCurrentWindow().label === "logger") {
  import("./Logger.svelte").then(({default: Logger}) => mount(Logger, {target}));
} else {
  import("./App.svelte").then(({default: App}) => mount(App, {target}));
}
