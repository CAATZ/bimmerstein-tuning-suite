<script lang="ts">
  import {fitZoom,pasteSummary} from "./analysis";
  import {fixedEven} from "./numeric";
  import TransferPlot from "./TransferPlot.svelte";
  import TransferImport from "./TransferImport.svelte";
  import GridMenu, {menuKey} from "./GridMenu.svelte";
  import {invoke} from "@tauri-apps/api/core";
  import { onMount, tick } from "svelte";
  import { heat, palettes, type Palette } from "./document";
  import { loadTransfers, mergeTransfers, number, rectangle, saveTransfers, studioCopy, studioPaste, transferCopy,
    transferLabel, transferVolts, type Transfer } from "./analysis";

  let {initial, paletteName, onClose, onSave}:{
    initial?:Transfer[]; paletteName:Palette; onClose:()=>void; onSave:(entries:Transfer[])=>void;
  }=$props();
  let dialog:HTMLDialogElement, file:HTMLInputElement;
  let importReview:ReturnType<typeof TransferImport>;
  let cellMenu:ReturnType<typeof GridMenu>;
  let input=$state<HTMLInputElement>();
  let records=$state.raw<Transfer[]>([]), index=$state(-1);
  let baseline:Transfer[]=[];
  let readFailed=$state(false), missing=$state(false);
  let busy=$state(true), error=$state("");
  let name=$state(""), diameter=$state(""), draft=$state<string|null>(null);
  let draftTouched=false;
  let cursor=$state(0), anchor=$state(0), zoom=$state(0);
  let history=$state.raw<number[][]>([]), step=$state(0);
  let query=$state(""),curves=$state(false),compareId=$state("");
  const visible=$derived(records.map((r,i)=>({r,i})).filter(({r})=>(r.display_name+" "+r.id).toLowerCase().includes(query.trim().toLowerCase())));
  const targetVisible=$derived(visible.some(row=>row.i===index));
  const comparison=$derived(records.find((r,i)=>i!==index&&r.id===compareId));
  const values=$derived(history[step]??[]);
  const low=$derived(Math.min(...values)), high=$derived(Math.max(...values));
  let selected=$state.raw<number[]>([]);
  const selection=$derived(new Set(selected));
  const labels=$derived(values.map(v=>fixedEven(v,2)));
  let pasteNotice=$state("");
  let viewport=$state<HTMLDivElement>(), limited=$state(false);
  $effect(()=>{
    const area=viewport;
    if(!area || zoom)return;
    void labels;
    const measure=()=>{
      fitZoom(area,14,64);
      limited=area.scrollHeight>area.clientHeight || area.scrollWidth>area.clientWidth;
    };
    const observer=new ResizeObserver(measure);
    observer.observe(area,{box:"border-box"});
    measure();
    return ()=>observer.disconnect();
  });
  const axes=transferVolts.slice(0,16);
  const rows=transferVolts.filter((_,i)=>i%16===0);

  onMount(()=>{
    dialog.showModal();
    void load();
  });

  async function load(){
    busy=true;
    try {
      const loaded=initial??await loadTransfers();
      missing=loaded===null;
      records=loaded??[];
      baseline=records;
      readFailed=false;
      select(records.length?0:-1);
    } catch(e){
      readFailed=true;
      error="Could not load the profile catalog. The existing file is preserved. "+String(e);
    } finally {busy=false;}
  }
  export function canLeave(){
    if(!dialog.open)return true;
    if(busy)return false;
    const current=records[index];
    const pending=current && (
      name.trim()!==current.display_name || diameter!==String(current.default_tube_diameter_in)
      || draft!==null && draftTouched
      || values.some((v,i)=>v!==current.flow_values_kg_per_hr[i])
    );
    if(!pending && (records===baseline || JSON.stringify(records)===JSON.stringify(baseline)))return true;
    error="There are unsaved MAF transfers. Choose Save to keep them or Cancel to discard them before closing.";
    return false;
  }

  function select(row:number){
    index=row;
    pasteNotice="";
    const current=records[row];
    name=current?.display_name??"";
    diameter=current?String(current.default_tube_diameter_in):"";
    history=current?[current.flow_values_kg_per_hr]:[];
    cursor=anchor=step=0;
    selected=[];
    draft=null; error="";
  }
  function commit(){
    if(index<0)return true;
    if(!commitCell())return false;
    try {
      const inches=number(diameter);
      if(inches<=0)throw new Error("Enter a positive inside diameter in inches.");
      const old=records[index];
      if(old.display_name===name.trim() && old.default_tube_diameter_in===inches && old.flow_values_kg_per_hr===values)return true;
      const updated={...old,display_name:name.trim(),default_tube_diameter_in:inches,flow_values_kg_per_hr:values};
      records=records.map((row,i)=>i===index?updated:row);
      return true;
    } catch(e){error=String(e); return false;}
  }
  function duplicate(){
    if(!commit()||index<0)return;
    const original=records[index];
    records=[...records,{...original,id:"user-"+crypto.randomUUID().replaceAll("-",""),display_name:original.display_name+" copy"}];
    query="";
    select(records.length-1);
  }
  async function exportFiles(){
    if(!commit())return;
    busy=true;
    try{await invoke("export_transfers",{records});}
    catch(e){error=String(e);}
    finally{busy=false;}
  }
  function add(){
    query="";
    if(!commit())return;
    records=[...records,{id:"user-"+crypto.randomUUID().replaceAll("-",""),display_name:"New MAF Transfer Function",
      default_tube_diameter_in:3,flow_values_kg_per_hr:Array(256).fill(0)}];
    select(records.length-1);
  }
  function remove(){
    records=records.filter((_,i)=>i!==index);
    select(Math.min(index,records.length-1));
  }
  async function importFile(){
    const picked=file.files?.[0];
    file.value="";
    if(!picked || !commit())return;
    busy=true;
    try {
      const incoming=await importReview.review(await picked.text(),records);
      if(!incoming)return;
      query="";records=mergeTransfers(records,incoming);
      select(records.indexOf(incoming[0]));
    } catch(e){error=String(e);}
    finally {busy=false;}
  }
  async function save(){
    if(readFailed || !commit())return;
    const unnamed=records.findIndex(r=>!r.display_name);
    if(unnamed>=0){select(unnamed);error="Enter a name for this MAF.";return;}
    busy=true;
    try {
      await saveTransfers(records);
      dialog.close("saved");
    } catch(e){error=String(e);}
    finally {busy=false;}
  }
  function record(changed:number[]){
    if(changed.every((v,i)=>v===values[i]))return false;
    history=[...history.slice(0,step+1),changed].slice(-100);
    step=history.length-1;
    return true;
  }
  function commitCell(){
    if(draft===null)return true;
    if(!draftTouched){draft=null;return true;}
    try {
      const value=number(draft);
      const edited=values.slice();
      for(const i of selected.length?selected:[cursor])edited[i]=value;
      record(edited);
      draft=null;error="";return true;
    } catch(e){error=String(e);input?.focus();return false;}
  }
  async function edit(text?:string){
    if(!selection.has(cursor))selected=[cursor];
    draftTouched=text!==undefined;
    draft=text??String(values[cursor]);
    await tick();
    input?.focus();
  }
  async function focusCell(){
    await tick();
    dialog.querySelector<HTMLElement>('td[tabindex="0"]')?.focus();
  }
  function point(i:number,extend=false,add=false){
    if(!commitCell())return;
    cursor=i;
    if(!extend)anchor=i;
    selected=extend?rectangle(anchor,i,16):add?(selection.has(i)?selected.filter(n=>n!==i):[...selected,i]):[i];
    void focusCell();
  }
  function copy(e?:ClipboardEvent,indices=selected){
    if(draft!==null)return;
    e?.preventDefault();
    const text=studioCopy(values.map(transferLabel),axes,rows,indices);
    if(e)e.clipboardData?.setData("text/plain",text);
    else writeClipboard(text);
  }
  function writeClipboard(text:string){
    navigator.clipboard.writeText(text).catch(()=>error="Could not copy the transfer.");
  }
  async function paste(e?:ClipboardEvent,indices=selected){
    if(draft!==null || busy)return;
    e?.preventDefault();
    const before=values, initial=selected, start=cursor;
    try{
      const text=e?e.clipboardData?.getData("text/plain")??"":await navigator.clipboard.readText();
      if(!dialog?.open || values!==before || selected!==initial || cursor!==start || draft!==null || busy || curves)return;
      const pasted=studioPaste(values,text,16,indices,cursor);
      pasteNotice=pasteSummary(pasted);
      if(record(pasted.values)){
        selected=pasted.touched;
        anchor=cursor=selected[0];
        void focusCell();
      }
    }catch(e){error=e instanceof DOMException?"Could not paste. Try Ctrl+V in the grid.":String(e instanceof Error?e.message:e);}
  }
  function selectAll(){anchor=0;point(255,true);}
  function context(e:MouseEvent|KeyboardEvent,i:number){
    if(draft!==null || busy || e.target instanceof HTMLInputElement)return;
    const inside=selection.has(i), target=inside?selected:[i];
    void cellMenu.openCell(e,[
      {name:target.length>1?"Edit "+target.length+" selected cells…":"Edit value…",icon:"set-value",key:"F2",
        run:()=>{cursor=i;if(!inside)anchor=i;void edit();}},
      {name:"Undo",icon:"undo",key:"Ctrl+Z",separator:true,disabled:!step,run:()=>step--},
      {name:"Redo",icon:"redo",key:"Ctrl+Y",disabled:step>=history.length-1,run:()=>step++},
      {name:inside?"Copy selection":"Copy cell",icon:"copy",separator:true,key:inside?"Ctrl+C":undefined,run:()=>copy(undefined,target)},
      {name:"Copy table",icon:"copy-table",key:"Ctrl+Shift+C",run:()=>writeClipboard(transferCopy(values))},
      {name:"Paste",icon:"paste",key:"Ctrl+V",run:()=>paste(undefined,target)},
      {name:"Clear selection",icon:"clear-selection",separator:true,disabled:!selected.length,run:()=>selected=[]},
      {name:"Select all",key:"Ctrl+A",run:selectAll}
    ]);
  }
  function key(e:KeyboardEvent){
    if(draft!==null){
      if(e.key==="Escape" || e.key==="Enter"){
        e.preventDefault();
        if(e.key==="Escape"){draft=null;error="";}
        if(commitCell())void focusCell();
      }
      return;
    }
    if(menuKey(e)){context(e,cursor);return;}
    const k=e.key.toLowerCase();
    if(e.ctrlKey || e.metaKey){
      if(k==="z" || k==="y"){
        step=Math.max(0,Math.min(history.length-1,step+(k==="y"||e.shiftKey?1:-1)));
      }else if(k==="c" && e.shiftKey){
        writeClipboard(transferCopy(values));
      }else if(k==="a")selectAll();
      else return;
    }else if(k==="enter" || k==="f2")void edit();
    else if(/^[0-9.+-]$/.test(k))void edit(k);
    else {
      const moves:Record<string,number>={arrowleft:cursor%16?-1:0,arrowright:cursor%16===15?0:1,arrowup:-16,arrowdown:16};
      if(!(k in moves))return;
      const next=cursor+moves[k];
      if(next>=0 && next<256)void point(next,e.shiftKey);
    }
    e.preventDefault();
  }
</script>

<dialog aria-label="MAF Transfer Function Manager" bind:this={dialog}
  oncancel={e=>{if(busy)e.preventDefault();}}
  onclose={()=>dialog.returnValue==="saved"?onSave(records):onClose()}>
  <h2>MAF Transfer Functions</h2>
  <div class="body" aria-busy={busy}>
    <div class="list">
      <input type="search" placeholder="Find transfer…" aria-label="Find transfer" bind:value={query}/>
      <select aria-label="MAF transfers" size="10" disabled={busy}
        onchange={e=>{const list=e.currentTarget;const next=Number(list.value);if(commit())select(next);else list.value=String(index);}}>
        {#each visible as {r:row,i} (row.id)}
          {@const label=(i===index?name.trim():row.display_name)||"(Unnamed MAF)"}
          <option value={i} selected={i===index} title={label}>{label}</option>
        {/each}
      </select>
      <div class="controls">
        <button disabled={busy || readFailed} onclick={add}>Add</button>
        <button disabled={busy || !targetVisible} onclick={duplicate}>Duplicate</button>
        <button disabled={busy || readFailed} title="Add entries or update matching IDs from a v1 JSON file" onclick={()=>file.click()}>Import…</button>
        <button disabled={busy||!records.length} onclick={exportFiles}>Export…</button>
        <input hidden bind:this={file} type="file" accept=".json" onchange={importFile}/>
        <button class="destructive" disabled={busy || !targetVisible} title="Remove this transfer from the working catalog. Save to keep the deletion." onclick={remove}>Delete</button>
      </div>
    </div>
    {#if index>=0}
      <div class="details">
        <label>MAF name<input bind:value={name} disabled={busy}/></label>
        <label>Default inside diameter (in)<input inputmode="decimal" bind:value={diameter} disabled={busy}/></label>
        <div class="controls">
          <button aria-pressed={!curves} onclick={()=>curves=false}>Grid</button>
          <button aria-pressed={curves} onclick={()=>curves=true}>Curve</button>
          <select aria-label="Compare transfer" bind:value={compareId} onchange={()=>curves=true}>
            <option value="">Compare with…</option>
            {#each records as item,i}{#if i!==index}<option value={item.id}>{item.display_name}</option>{/if}{/each}
          </select>
        </div>
        {#if curves}
          <TransferPlot {name} {values} other={comparison?.flow_values_kg_per_hr} label={comparison?.display_name} at={cursor} select={i=>point(i)}/>
        {:else}
        <div class="scroll" bind:this={viewport}>
          <table role="grid" aria-label="Transfer function in kg/hr" onkeydown={key} oncopy={copy} onpaste={paste}
            style:font-size={zoom?zoom+"%":""}>
            <thead><tr><th scope="col">V</th>{#each axes as v}<th>{v.toFixed(2)}</th>{/each}</tr></thead>
            <tbody>
              {#each axes as _,r}
                <tr><th>{transferVolts[r*16].toFixed(2)}</th>
                  {#each axes as _,c}
                    {@const i=r*16+c}
                    <svelte:element this={"td"} role="gridcell" aria-selected={selection.has(i)}
                      title={transferVolts[i]+" V · "+values[i]+" kg/hr"} tabindex={cursor===i?0:-1}
                      style={heat(values[i],low,high,paletteName)} oncontextmenu={e=>context(e,i)}
                      onpointerdown={e=>{
                        if(e.target===input)return;
                        if(e.button===0)point(i,e.shiftKey,e.ctrlKey||e.metaKey);
                        else e.preventDefault();
                      }}
                      onpointerenter={e=>{if(e.buttons===1 && draft===null && !e.ctrlKey && !e.metaKey)point(i,true);}}
                      ondblclick={()=>edit()}>
                      {#if i===cursor && draft!==null}
                        <input bind:this={input} aria-label="Flow in kg/hr" value={draft}
                          oninput={e=>{draftTouched=true;draft=e.currentTarget.value;error="";}} onblur={commitCell}/>
                      {:else}{labels[i]}{/if}
                    </svelte:element>
                  {/each}
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        {/if}
        <div class="controls">
          {#if !curves}
            <div class="range">{fixedEven(low,2)}
              <span style:background={"linear-gradient(to right,"+(palettes[paletteName]).join(",")+")"}></span>
              {fixedEven(high,2)} kg/hr</div>
          {/if}
          <button title="Undo a cell edit in this transfer" disabled={!step} onclick={()=>step--}>Undo</button>
          <button title="Redo a cell edit in this transfer" disabled={step>=history.length-1} onclick={()=>step++}>Redo</button>
          {#if !curves}
            <select aria-label="Table zoom" bind:value={zoom}>
              <option value={0}>{limited?"Fit · scroll":"Fit"}</option>
              {#each [75,100,125,150,200] as n}<option value={n}>{n}%</option>{/each}
            </select>
          {/if}
        </div>
      </div>
    {:else if readFailed}
      <p>Restore a supported v1 catalog, then retry loading it.</p>
    {:else}
      <p>{busy?"Reading transfers…":(missing?"New catalog.":"Empty catalog.")+" Add a transfer or import a v1 JSON catalog. Save keeps the changes in this editor’s catalog."}</p>
    {/if}
  </div>
  {#if error}<div role="alert" class="failed">{error}</div>{/if}
  <div class="actions">
    {#if index>=0 && !targetVisible}
      <small role="status">{visible.length?"Selected transfer hidden by filter.":"No matching transfers."}</small>
      <button onclick={()=>query=""}>Show selected transfer</button>
    {:else if pasteNotice}<small role="status">{pasteNotice}</small>{/if}
    {#if readFailed}<button class="primary" disabled={busy} onclick={load}>Retry</button>{/if}
    <button disabled={busy} onclick={()=>dialog.close()}>Cancel</button>
    <button class:primary={!readFailed} disabled={busy || readFailed} onclick={save}>Save</button>
  </div>
  <GridMenu bind:this={cellMenu} label="Transfer cell commands" back={focusCell}/>
</dialog>
<TransferImport bind:this={importReview}/>

<style>
  dialog {width:min(1180px,96vw);height:min(760px,94dvh);max-width:96vw;max-height:94dvh;padding:0;overflow:hidden}
  dialog[open] {display:flex;flex-direction:column}
  h2 {color:inherit;font-weight:600}
  .body {display:grid;grid-template-columns:minmax(12em,24%) minmax(0,1fr);gap:var(--space-4);padding:var(--space-3);overflow:auto;flex:1;min-width:0;min-height:0}
  .list,.details {display:flex;flex-direction:column;min-height:13em;gap:var(--space-2);min-width:0}
  button,select,label input,input[type=search] {min-height:var(--control-sm)}
  .controls select{min-width:0;max-width:100%}
  .list input[type=search]{min-width:0;padding:var(--space-1) var(--space-2);background:var(--control);font:inherit;color:var(--text);border:1px solid var(--input-line);border-radius:var(--radius)}
  .list select {flex:1;min-height:4em;padding:0;border-radius:0;display:block;background:var(--bg)}
  option {padding:4px 8px}
  .controls {display:flex;align-items:center;flex-wrap:wrap;gap:var(--space-2)}
  .list .controls {display:grid;grid-template-columns:repeat(2,minmax(0,1fr))}
  .list button {padding-inline:var(--space-1)}
  .list .destructive {grid-column:1/-1}
  .details label {margin:0;display:grid;grid-template-columns:13em minmax(0,1fr);align-items:center;color:var(--dim)}
  label input {font:inherit;color:var(--text);border:1px solid var(--input-line);padding:var(--space-1) var(--space-2);background:var(--control);border-radius:var(--radius);min-width:0}
  .scroll {container-type:size;min-height:8em;scroll-padding:2.5em 0 0 5em}
  table {min-width:calc(100% - 1px);height:calc(100% - 1px)}
  thead th:first-child {z-index:3}
  td,th {min-width:0;padding:0 2px;height:1.95em;white-space:nowrap}
  td:focus-visible {outline:2px solid white;box-shadow:inset 0 0 0 4px #17191d}
  td input {padding:0}
  .range {display:flex;gap:var(--space-2);align-items:center;flex:1;min-width:12em;font:1em var(--mono);font-variant-numeric:tabular-nums}
  .range span {height:1.6em;flex:1}
  .actions {align-items:center;margin:0;padding:var(--space-2) var(--space-3);background:var(--bar)}
  .actions small {margin-right:auto;color:var(--dim)}
  .actions button {min-width:6em;min-height:var(--control-md)}
  .failed {max-height:16dvh}
  @media(max-width:44rem){
    .body {grid-template-columns:minmax(0,1fr);grid-template-rows:max(6em,calc(3 * var(--control-sm) + var(--space-2))) minmax(17em,1fr);gap:var(--space-3);padding:var(--space-2)}
    .list {min-height:0;display:grid;grid-template-columns:minmax(0,1fr) auto;grid-template-rows:auto minmax(0,1fr)}
    .list .controls{grid-column:2;grid-row:span 2;overflow:auto;gap:var(--space-1)}
    .list select{min-height:0;grid-column:1;grid-row:2}
    .list select {min-width:0}
    .list .controls {max-width:12em}
    .details label {grid-template-columns:minmax(0,1fr) minmax(0,1fr)}
  }
</style>
