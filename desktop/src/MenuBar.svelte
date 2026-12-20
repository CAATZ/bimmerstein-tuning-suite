<script lang="ts">
  import {openPopover} from "./popovers";
  import { tick, untrack } from "svelte";
  import type {Choice} from "./commands";
  let {menus,updateAvailable,showUpdate}:{menus:()=>Record<string, Choice[]>;updateAvailable:boolean;showUpdate:()=>void}=$props();
  const names=untrack(()=>Object.keys(menus()));
  let branch=$state("");
  let bar: HTMLDivElement;
  let panel = $state<HTMLDivElement>();
  let current = $state("");
  let left = $state(0);
  let top = $state(0);
  let trigger:HTMLButtonElement;
  let previousFocus:HTMLElement|undefined;
  function close(){current="";branch="";}
  async function submenu(name:string){
    const previous=branch;
    branch=name;
    await tick();
    const buttons=Array.from(panel?.querySelectorAll<HTMLButtonElement>("button:enabled")??[]);
    const focus=name?buttons[1]:buttons.find(el=>el.textContent?.trim()===previous);
    (focus??buttons[0])?.focus();
    if(panel)left=Math.max(0,Math.min(left,innerWidth-panel.offsetWidth-4));
  }
  async function toggle(name:string,button:HTMLButtonElement) {
    if(current===name){close();return;}
    trigger=button;
    branch="";
    const box=button.getBoundingClientRect();
    top=box.bottom;
    left=box.left;
    current=name;
    await tick();
    if(!panel)return;
    left=Math.max(0,Math.min(left,innerWidth-panel.offsetWidth-4));
    panel.querySelector<HTMLElement>("button:enabled")?.focus();
  }
  function access(e:KeyboardEvent){
    if(!e.altKey || e.shiftKey || e.ctrlKey || e.defaultPrevented || e.repeat || document.querySelector("dialog[open],"+openPopover))return;
    const index=names.findIndex(name=>name[0].toLowerCase()===e.key.toLowerCase());
    if(index<0)return;
    e.preventDefault();
    const button=bar.querySelectorAll<HTMLButtonElement>(":scope > button")[index];
    button.focus();
    void toggle(names[index],button);
  }
  function keys(e:KeyboardEvent) {
    if(!current && e.key==="Escape" && previousFocus?.isConnected){
      e.preventDefault();
      previousFocus.focus();
      return;
    }
    if(!current || !panel)return;
    if(branch && (e.key==="Escape" || e.key==="ArrowLeft")){
      e.preventDefault();void submenu("");return;
    }
    if(e.key==="ArrowRight" && document.activeElement?.getAttribute("aria-haspopup")==="true"){
      e.preventDefault();(document.activeElement as HTMLButtonElement).click();return;
    }
    if(e.key==="Escape"){e.preventDefault(); close();trigger.focus();}
    if(e.key==="Tab"){close();return;}
    if(["ArrowUp","ArrowDown"].includes(e.key)){
      e.preventDefault();
      const items=[...panel.querySelectorAll<HTMLButtonElement>("button:enabled")];
      const i=items.findIndex(item=>item===document.activeElement);
      items[(items.length+i+(e.key==="ArrowDown"?1:-1))%items.length]?.focus();
    }
    if(["ArrowLeft","ArrowRight"].includes(e.key)){
      e.preventDefault();

      const i=(names.indexOf(current)+names.length+(e.key==="ArrowRight"?1:-1))%names.length;
      void toggle(names[i],bar.querySelectorAll<HTMLButtonElement>(":scope > button")[i]);
    }
  }
</script>
<svelte:window onkeydown={access} onresize={close} onpointerdown={e=>{if(!bar.contains(e.target as Node))close();}}/>
<div class="menubar" bind:this={bar}
  onfocusin={e=>{if(e.relatedTarget instanceof HTMLElement && !bar.contains(e.relatedTarget))previousFocus=e.relatedTarget;}}
  onfocusout={e=>{if(e.relatedTarget instanceof Node && !bar.contains(e.relatedTarget))previousFocus=undefined;}}>
  {#each names as name}
    <button aria-label={name+" menu"} aria-keyshortcuts={"Alt+"+name[0]} aria-expanded={current===name} onkeydown={keys}
      onclick={e=>toggle(name,e.currentTarget)}>{name}</button>
  {/each}
  {#if updateAvailable}
    <button class="available" title="Update available" aria-label="Update available" onclick={()=>{close();showUpdate();}}>
      <span aria-hidden="true">●</span> <span class="caption">Update available</span>
    </button>
  {/if}
  {#if current}
    {@const choices=menus()[current]}
    {@const items=branch?choices.find(c=>c.name===branch)?.items:choices}
    <div class="panel" bind:this={panel} style:top={top+"px"} style:left={left+"px"}>
      {#if branch}<button onkeydown={keys} onclick={()=>submenu("")}>‹ {branch}</button>{/if}
      {#each items??[] as item}
        <button onkeydown={keys} class:separator={item.separator} disabled={item.disabled} aria-pressed={item.checked} aria-haspopup={item.items?true:undefined}
          title={item.hint??item.name} aria-label={item.items||item.checked!==undefined?item.name:undefined}
          onclick={()=>{
            if(item.items){void submenu(item.name);return;}
            close();trigger.focus();item.run?.();
          }}>
          {#if item.icon}<i aria-hidden="true" style:--icon={"url('/icons/"+item.icon+".svg')"}></i>{/if}
          <span>{item.name}</span>{#if item.key}<small>{item.key}</small>{/if}
        </button>
        {#if item.hint && (item.icon==="undo-all" || item.icon==="revert-flag")}
          <small class="consequence">{item.hint}</small>
        {/if}
      {/each}
    </div>
  {/if}
</div>
<style>
  .menubar .available {margin-left:auto;color:var(--chart);font-weight:600}
  @container editor (max-width:44em){.available .caption{display:none}}
  .menubar {display:flex;flex:none;overflow-x:auto;scrollbar-width:thin;min-height:max(var(--control-sm),2em);background:var(--bar);padding-inline:var(--space-1)}
  button {border:0;background:none;padding:0 var(--space-2);white-space:nowrap;min-height:var(--control-sm)}
  @container editor (width < 34em){.menubar > button {padding-inline:var(--space-1)}}
  button[aria-expanded=true] {background:var(--control)}
  .panel {position:fixed; z-index:1000; background:var(--panel); border:1px solid var(--line); box-shadow:0 4px 12px #0004;
    padding:4px; min-width:min(17em,94vw); max-width:96vw; max-height:75vh; overflow:auto}
  .panel button {display:flex;width:100%;justify-content:space-between;gap:var(--space-6);padding:var(--space-1) var(--space-2);text-align:left}
  .panel button.separator {margin-top:var(--space-2)}
  .panel .consequence {display:block;max-width:25em;padding:0 var(--space-2) var(--space-1) 2.6em;color:var(--dim);white-space:normal}
  button:is(:focus-visible,:hover)+.consequence {color:var(--warn)}
  .panel span {overflow:hidden;text-overflow:ellipsis}
  .panel:has(i) button {position:relative;padding-left:2.45em}
  i {position:absolute;left:.6em}
  .panel button[aria-haspopup=true]::after {content:"›"}
  .panel button[aria-pressed=true]::after {content:"✓";color:var(--accent)}
  small {color:var(--dim)}
</style>
