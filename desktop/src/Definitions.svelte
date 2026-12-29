<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { tick } from "svelte";
  import type { View } from "./document";

  type Row = { format:string;size:number; path:string; rom_count:number; warnings:string[]; error:string|null };
  type Opened = { image?:string; view:View|null; choices:string[]; multiple:boolean };
  let { opened, failed, hasLibrary=$bindable(false) }:{
    opened:(doc:View)=>void; failed:(message:string)=>void; hasLibrary:boolean;
  }=$props();

  let manager:HTMLDialogElement, picker:HTMLDialogElement;
  let addButton:HTMLButtonElement;
  let files=$state.raw<Row[]>([]);
  let order=$state<number[]>([]);
  let appliedOrder:number[]|undefined;
  let selected=$state(-1), dragged=-1;
  let message=$state(""), waiting=$state(false);
  let pendingOpen=$state<"dialog"|"queue"|null>(null),environment=$state(false);
  let choosingImage=$state("");
  let choice=$state(-1), choices=$state<string[]>([]), multiple=$state(false);
  const name=(path:string)=>path.split(/[\\/]/).at(-1);
  // Files with the same name may also share a parent folder name. Show
  // enough trailing folders to distinguish them without repeating the root.
  const folders=$derived.by(()=>{
    const groups=new Map<string,number[]>();
    const hints=new Map<number,string>();
    for(const id of order){
      const file=name(files[id].path)!.toLowerCase();
      const group=groups.get(file)??[];
      group.push(id);
      groups.set(file,group);
    }
    for(const ids of groups.values()){
      if(ids.length<2)continue;
      const paths=ids.map(id=>files[id].path.split(/[\\/]/).slice(0,-1));
      const depth=Math.max(...paths.map(parts=>parts.length));
      let n=1;
      const tail=(parts:string[])=>parts.slice(-n).join("\\");
      while(n<depth && new Set(paths.map(parts=>tail(parts).toLowerCase())).size<ids.length)n++;
      ids.forEach((id,i)=>hints.set(id,tail(paths[i])));
    }
    return hints;
  });
  const activeFile=$derived(files[order[selected]]);

  export function show(resume:"dialog"|"queue"|null=null){
    pendingOpen=resume;
    appliedOrder=undefined;
    void invoke<boolean>("environment_definitions").then(v=>environment=v);
    files=[]; order=[]; selected=-1;
    manager.showModal();
    void refresh(false);
  }

  async function refresh(add:boolean){
    message=""; waiting=true;
    try {
      const extra=await invoke<Row[]>("definition_rows",{add});
      const start=files.length;
      files=[...files,...extra];
      order.push(...extra.map((_,i)=>start+i));
      if(extra.length) selected=add?order.length-1:0;
    } catch(e){ message=String(e); }
    finally {
      waiting=false;
      await focusSelection();
    }
  }

  async function focusSelection(){
    await tick();
    if(manager.open)(manager.querySelector<HTMLButtonElement>('[aria-selected=true]')??addButton).focus();
  }
  function listKey(e:KeyboardEvent,i:number,force=false){
    const last=(force?choices.length:order.length)-1;
    let next;
    switch(e.key){
      case "Home": next=0;break;
      case "End": next=last;break;
      case "ArrowUp": next=Math.max(0,i-1);break;
      case "ArrowDown": next=Math.min(last,i+1);break;
      case "Enter":
        if(force && choice===i){ e.preventDefault();void choose(); }
        return;
      default: return;
    }
    e.preventDefault();
    if(force)choice=next;
    else selected=next;
    const list=(e.currentTarget as HTMLButtonElement).parentElement!;
    (list.children[next] as HTMLButtonElement).focus();
  }
  function move(from:number,to:number){
    if(from<0 || to<0 || to>=order.length)return;
    const [id]=order.splice(from,1);
    order.splice(to,0,id);
    selected=to;
    message="";
    void focusSelection();
  }
  function remove(){
    order.splice(selected,1);
    selected=Math.min(selected,order.length-1);
    message="";
    void focusSelection();
  }

  async function apply(close:boolean){
    waiting=true;
    try {
      // The row IDs remain stable until the manager is reopened.
      if(!appliedOrder || order.length!==appliedOrder.length || order.some((id,i)=>id!==appliedOrder?.[i])){
        const snapshot=[...order];
        await invoke("apply_definitions",{order:snapshot});
        appliedOrder=snapshot;
      }
      hasLibrary=!!appliedOrder.length;
      environment=false;
      message="Applied";
      if(close){
        const resume=pendingOpen;
        pendingOpen=null;
        manager.close();
        if(resume && hasLibrary)void open(resume==="queue");
      }
    } catch(e){ message=String(e); }
    finally { waiting=false; }
  }

  let loadChoice:((index:number)=>Promise<void>)|undefined;
  export async function pick<T>(labels:string[], matches:boolean, load:(index:number)=>Promise<T>,image=""){
    choosingImage=image;
    let chosen:T|undefined;
    loadChoice=async index=>{chosen=await load(index);};
    choices=labels; multiple=matches; choice=-1; message="";
    await tick();
    picker.showModal();
    await new Promise<void>(done=>picker.addEventListener("close",()=>done(),{once:true}));
    loadChoice=undefined;
    return chosen;
  }

  function resolve(result:Opened){
    return result.view??pick(result.choices,result.multiple,index=>invoke<View>("choose_definition",{index}),result.image);
  }

  export async function reload({id,revision,table}:View,discard:boolean){
    return resolve(await invoke<Opened>("reload_image",{id,revision,table,discard}));
  }

  export async function recent(index:number){
    const view=await resolve(await invoke<Opened>("open_recent",{index}));
    if(view)opened(view);
  }
  export async function open(startup=false,drop=false){
    if((drop || !startup) && !hasLibrary){show(drop?"queue":"dialog");return;}
    while(true){
      try {
        const result=await invoke<Opened|null>("open_image",{source:startup?"queue":"dialog"});
        if(!result)return;
        const view=await resolve(result);
        if(view)opened(view);
      } catch(e){ failed(String(e)); }
      startup=true;
    }
  }

  function closeManager(){
    if(pendingOpen==="queue"){
      void invoke("open_image",{source:"cancelQueue"}).catch(e=>failed(String(e)));
    }
    pendingOpen=null;
  }

  async function choose(){
    if(waiting || choice<0 || !loadChoice)return;
    waiting=true;
    try {
      await loadChoice(choice);
      picker.close();
    } catch(e){message=String(e);}
    finally {waiting=false;}
  }
</script>

<dialog aria-label="Definition Manager" class:resume={pendingOpen!==null} bind:this={manager} onclose={closeManager}>
  <h2>Definition Manager</h2>
  {#if pendingOpen==="dialog"}
    <p>{order.length?"Next, choose your ROM file.":"Add an XML or XDF definition, then choose your ROM file."}</p>
  {:else if pendingOpen==="queue"}
    <p>Add an XML or XDF definition to open the ROM files you dropped.</p>
  {:else}<p>Definition files, highest priority first. Drag to reorder.</p>{/if}
  {#if environment}<p>Using ECUEDITOR_DEFS for this session. Apply to use this list as the saved priority.</p>{/if}
  <div class="list" role="listbox" aria-label="Definition files" aria-busy={waiting}>
    {#each order as id,i (id)}
      {@const row=files[id]}
      <button role="option" aria-selected={i===selected} draggable="true" disabled={waiting}
        tabindex={i===selected?0:-1} onkeydown={e=>listKey(e,i)}
        title={[row.path,...row.warnings].join("\n")}
        ondragstart={e=>{dragged=i;e.dataTransfer?.setData("text/plain",String(i));}}
        ondragend={()=>dragged=-1} ondragover={e=>e.preventDefault()}
        ondrop={e=>{e.preventDefault();move(dragged,i);}} onclick={()=>selected=i}>
        <span class="file" class:invalid={!!row.error}>
          <span>{i+1} · {row.error?"✗":"✓"}</span>
          <bdi>{name(row.path)}</bdi>
          {#if !row.error}<span>{row.rom_count} ROM {row.rom_count===1?"definition":"definitions"}{row.warnings.length?", "+row.warnings.length+" skipped":""}</span>{/if}
        </span>
        {#if folders.has(id)}<small>{folders.get(id)}</small>{/if}
        {#if row.error}<span class="invalid">{row.error.replace("Could not read "+row.path+". ","")}</span>{/if}
      </button>
    {:else}<p>{waiting?"Reading definitions…":"No definition files"}</p>{/each}
  </div>
  <div class="controls">
    <button bind:this={addButton} disabled={waiting} onclick={()=>refresh(true)}>Add…</button>
    <button class="destructive" disabled={waiting || selected<0} onclick={remove}>Remove</button>
    <button disabled={waiting || selected<=0} onclick={()=>move(selected,selected-1)}>Move up</button>
    <button disabled={waiting || selected<0 || selected+1>=order.length} onclick={()=>move(selected,selected+1)}>Move down</button>
  </div>
  {#if activeFile}
    <div class="path">
      <input aria-label="Selected definition path" readonly value={activeFile.path} title={activeFile.path}
        onfocus={e=>e.currentTarget.select()}/>
      <small>{activeFile.format} · {activeFile.size.toLocaleString()} bytes</small>
    </div>
    {#if activeFile.warnings.length}
      <details><summary>Definition warnings ({activeFile.warnings.length})</summary>{#each activeFile.warnings as w}<p>{w}</p>{/each}</details>
    {/if}
  {/if}
  {#if message}<p role="status">{message}</p>{/if}
  <div class="actions">
    <button class="primary" disabled={waiting || (pendingOpen!==null && !order.length)} onclick={()=>apply(true)}>
      {pendingOpen==="dialog"?"Continue to Open ROM…":pendingOpen==="queue"?"Open dropped files":"OK"}
    </button>
    <button disabled={waiting} onclick={()=>apply(false)}>Apply</button>
    <button onclick={()=>manager.close()}>Cancel</button>
  </div>
</dialog>

<dialog bind:this={picker} aria-labelledby="choice-title" oncancel={e=>{if(waiting)e.preventDefault();}}>
  <h2 id="choice-title">{multiple?"Choose definition":"No matching definition"}</h2>
  {#if choosingImage}<strong class="bin" title={choosingImage}>{choosingImage.split(/[\\/]/).pop()}</strong>{/if}
  <p>{multiple?"Several XDFs match this BIN. Choose the one for your calibration.":"Choose the ECU definition for this BIN."}</p>
  <div class="list" role="listbox" aria-label="Definitions">
    {#each choices as label,i}
      <button role="option" disabled={waiting} aria-selected={choice===i}
        tabindex={i===Math.max(0,choice)?0:-1} onkeydown={e=>listKey(e,i,true)}
        onclick={()=>choice=i} ondblclick={choose}>{label}</button>
    {/each}
  </div>
  {#if message}<p role="alert">{message}</p>{/if}
  <div class="actions">
    <button class="primary" disabled={waiting || choice<0} onclick={choose}>Load as selected definition</button>
    <button disabled={waiting} onclick={()=>picker.close()}>Cancel</button>
  </div>
</dialog>

<style>
  .bin {display:block;overflow-wrap:anywhere;margin-block:.5em}
  dialog {width:46.67em; padding:0 1em .8em; max-height:94dvh}
  dialog[open] {display:flex;flex-direction:column}
  h2 {margin:0 -1em; color:inherit; font-weight:600; padding:.5em 1em}
  p {margin:.6em 0}
  .list {height:14em;min-height:4.5em;overflow:auto; background:var(--bg); border:1px solid var(--line)}
  .list button {display:block; text-align:left; width:100%; background:none; border:0; padding:.5em .7em; overflow-wrap:anywhere}
  .list button[aria-selected=true] {background:var(--control); box-shadow:inset 3px 0 var(--accent);color:inherit}
  .list p {padding:0 .7em; color:var(--dim)}
  .file,.path {display:flex;align-items:center;gap:var(--space-2)}
  .file {font-variant-numeric:tabular-nums}
  .file bdi {flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;direction:rtl;text-align:left;font-weight:600}
  .file span:first-child {flex:none}
  .path {margin-top:var(--space-1)}
  .path input {flex:1;min-width:0;min-height:var(--control-sm);font:inherit;background:var(--bg);color:inherit;
    border:1px solid var(--input-line);border-radius:var(--radius);padding:0 var(--space-2)}
  .path small {margin:0}
  .invalid {color:var(--focus)}
  small {display:block; margin-top:var(--space-1); font-size:.94em; color:var(--dim)}
  .controls {display:flex;flex-wrap:wrap;gap:.5em; margin-top:.6em}
  .controls button:nth-child(3){margin-left:auto}
  .actions {position:sticky;bottom:-.8em;background:var(--panel);padding:.6em 0;margin-top:.4em}
  .actions button {min-width:6em}
  @media(max-width:30rem){
    .resume .controls {gap:var(--space-1)}
    .resume .controls button {padding-inline:var(--space-1)}
    .resume .actions {display:grid;grid-template-columns:1fr auto auto}
    .resume .actions button {min-width:4em}
    .resume .primary {white-space:normal;text-wrap:balance}
  }
  @media(max-height:25rem){
    .resume .list {min-height:2.5em}
    h2 {padding-block:.25em}
    p {margin:.35em 0}
    .controls {margin-top:.35em}
    .actions {margin-top:0;padding:.4em 0 0}
    .list button {padding:var(--space-1) var(--space-2)}
    .file span:last-child {font-size:.88em}
  }
</style>
