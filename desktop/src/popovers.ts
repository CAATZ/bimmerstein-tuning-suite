// WebView2 109 has modal dialogs but no popovers. A modal dialog reaches the
// top layer even inside a clipped toolbar, nested map or container query.
const native = typeof HTMLElement.prototype.showPopover === "function";
export const popoverTag = native ? "div" : "dialog";
export const openPopover = native ? ":popover-open" : "[popover][open]";

export function hidePanel(panel?:HTMLElement) {
  if (panel instanceof HTMLDialogElement) panel.close();
  else panel?.hidePopover();
}

export function showPanel(panel:HTMLElement) {
  if (!(panel instanceof HTMLDialogElement)) return panel.showPopover();
  if (panel.open) return;
  const trigger = document.querySelector<HTMLButtonElement>(
    `button[popovertarget="${CSS.escape(panel.id)}"]:not([popovertargetaction])`
  );
  if (!trigger) return;
  panel.showModal();
  trigger.setAttribute("aria-expanded","true");
  // Align the nearest edge, flip above the trigger when necessary and
  // keep the controls inside the viewport as the dialog content changes.
  const position = () => {
    if (!panel.isConnected || !panel.open) return observer.disconnect();
    const b = trigger.getBoundingClientRect();
    const y = b.bottom + 4 + panel.offsetHeight <= innerHeight - 8 ? b.bottom + 4 : b.top - panel.offsetHeight - 4;
    const x = b.left < innerWidth / 2 ? b.left : b.right - panel.offsetWidth;
    panel.style.inset = `${Math.max(8,y)}px auto auto ${Math.max(8,Math.min(x,innerWidth-panel.offsetWidth-8))}px`;
  };
  panel.style.margin = "0";
  const observer = new ResizeObserver(position);
  position();
  observer.observe(panel);
  observer.observe(document.documentElement);
  panel.addEventListener("close",()=>{
    observer.disconnect();
    if (!panel.open) trigger.setAttribute("aria-expanded","false");
  },{once:true});
}

if (!native) {
  document.addEventListener("click",event=>{
    const target = event.target;
    if (!(target instanceof Element)) return;
    const button = target.closest("button[popovertarget]");
    if (button) {
      const panel = document.getElementById(button.getAttribute("popovertarget")!);
      if (!(panel instanceof HTMLDialogElement)) return;
      event.preventDefault();
      if (button.getAttribute("popovertargetaction")==="hide") panel.close();
      else showPanel(panel);
    } else if (target instanceof HTMLDialogElement && target.matches(openPopover)) {
      const {left,right,top,bottom} = target.getBoundingClientRect();
      if (event.clientX<left || event.clientX>right || event.clientY<top || event.clientY>bottom) target.close();
    }
  },true);
}
