<script lang="ts">
  import { onMount, tick } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { compareValue, differenceScale, heat, type Area,type Palette, type ImportMode, type View } from "./document";
  import StudioZoom from "./StudioZoom.svelte";
  import {axisLabels} from "./workspace";
  import type {LimitedCell} from "./analysis";

  type Loaded = {file:number;name:string;path:string};
  type Candidate = {index:number;name:string;category:string;rows:number;cols:number;compatible:boolean};
  type Grid = Pick<View,"cells"|"x"|"y"|"unit">;
  type Change = {role:string;source:string;current:string;row:number;col:number;result:string;real:number};
  type Plan = {changes:Change[];rounded:number;limited:LimitedCell[];padding:number[];shared:string[];outside:number;held:[number,number][]};
  type Preview = {source:Grid;plan:Plan|null;error:string|null};
  let {docs,grid,light,selection, source, mode, pickDefinition, applied, onClose, colors=true, paletteName="Classic Rainbow", fontSize=11, compact=false}: {
    docs:View[];grid:View;light:boolean;selection:Area|null;source?:{id:number;active:number};mode?:ImportMode;
    pickDefinition:(choices:string[],load:(index:number)=>Promise<Loaded>,matches:boolean)=>Promise<Loaded|undefined>;
    applied:(doc:View)=>void;onClose:()=>void;
    colors?:boolean;paletteName?:Palette;fontSize?:number;compact?:boolean;
  }=$props();
  let dialog:HTMLDialogElement;
  let browseButton:HTMLButtonElement;
  let files=$state.raw<Loaded[]>([]);
  let donors=$derived([...docs.filter(d=>d.id!==grid.id),...files]);
  let current=$state(0), query=$state(""), selected=$state<number>(), method=$state<ImportMode>("axes");
  let partial=$state(false);
  let page=$state("Donor"), busy=$state(false), error=$state("");
  let viewport=$state<HTMLDivElement>();
  const font=$derived(Math.round(fontSize*96/72));
  let entries=$state.raw<Candidate[]>([]), preview=$state.raw<Preview>();
  let loadingCandidates=$state(true);
  let pair=$derived.by(()=>{
    const d=donors[current];
    if(!d)return;
    const donor="file" in d ? {file:d.file} : {id:d.id,revision:d.revision};
    return {id:grid.id,revision:grid.revision,table:grid.table,donor};
  });
  let filtered=$derived(entries.filter(e=>(e.name+" "+e.category).toLowerCase().includes(query.trim().toLowerCase())));
  let candidate=$derived(filtered.find(e=>e.index===selected)??filtered[0]);
  let request=$derived(candidate && pair ? {pair,index:candidate.index,mode:method,selection:partial?selection:null}:undefined);
  let plan=$derived(preview?.plan);
  let count=$derived(plan?.changes.length??0);
  let axes=$derived(plan?.changes.filter(c=>c.role!=="Cell").length??0);

  // The engine supplies the exact rounded result. Leave the live grid untouched.
  let result=$derived.by(()=>{
    if(!plan)return;
    const x=grid.x.slice(), y=grid.y.slice(), cells=grid.cells.map(row=>row.slice());
    for(const c of plan.changes){
      const row=c.role==="X"?x:c.role==="Y"?y:cells[c.row];
      const index=c.role==="Y"?c.row:c.col;
      row[index]={...row[index],real:c.real,text:c.result};
    }
    return {x,y,cells,unit:grid.unit};
  });
  const details=$derived.by(()=>{
    let extent=0;
    const info=new Map<string,string>();
    const origin=method==="resample" && grid.tables[grid.active].kind!=="Scalar"?"Resampled donor ":"Donor ";
    for(const c of plan?.changes??[]){
      const old=c.role==="X"?grid.x[c.col]:c.role==="Y"?grid.y[c.row]:grid.cells[c.row][c.col];
      if(c.role==="Cell")extent=Math.max(extent,Math.abs(c.real-old.real));
      info.set([c.role,c.row,c.col].join(), origin+c.source+" · Current "+c.current+" → "+c.result+" · Δ "+compareValue(c.real,old.real,false));
    }
    return {style:differenceScale(light,extent).style,info};
  });
  let shown=$derived(page==="Donor"?preview?.source:page==="Current"?grid:result);
  // A plan is indexed by destination positions, even when the donor has fewer breakpoints.
  const changes=$derived(page==="Result" || page==="Difference"?details.info:undefined);
  const columns=$derived(shown?axisLabels(shown.x,false):[]), rows=$derived(shown?axisLabels(shown.y,false):[]);
  // Held cells can be unchanged, or excluded by a partial import. Only the
  // engine's reviewed positions can identify them. Axes explain the boundary.
  const holds=$derived.by(()=>{
    const cells=new Map<number,{index:number;description:string}>();
    if(!preview?.plan || (page!=="Result" && page!=="Difference"))return cells;
    const bounds=(axis:Grid["x"],name:string)=>(target:number)=>{
      if(axis.length<2)return "";
      const first=axis[0].real,last=axis[axis.length-1].real;
      const limit=Math.max(Math.min(first,last),Math.min(Math.max(first,last),target));
      return target===limit?"":name+" "+target+" → "+limit;
    };
    const x=bounds(preview.source.x,"X"), y=bounds(preview.source.y,"Y");
    preview.plan.held.forEach(([r,c],index)=>{
      const edge=[x(grid.x[c].real),y(grid.y[r].real)].filter(Boolean).join(" · ");
      cells.set(r*grid.x.length+c,{index,description:edge});
    });
    return cells;
  });
  let focusedHold=$state(""), limitIndex=$state(0);
  const activeLimit=$derived(plan?.limited[limitIndex]);
  const limitText=(item:LimitedCell)=>"Requested "+item.requested+" → Stored "+item.stored+" "+grid.unit;
  const limits=$derived.by(()=>{
    const cells=new Map<number,number>();
    if(changes)plan?.limited.forEach((item,i)=>cells.set(item.index,i));
    return cells;
  });
  // A single position can be both held at a donor edge and limited by storage.
  const markers=$derived.by(()=>{
    const keys=[...new Set([...holds.keys(),...limits.keys()])].sort((a,b)=>a-b);
    return new Map(keys.map((key,index)=>[key,index]));
  });
  async function showLimit(direction:number){
    if(!plan?.limited.length)return;
    const total=plan.limited.length;
    const index=changes?(limitIndex+direction+total)%total:direction<0?total-1:0;
    if(!changes)page="Result";
    await tick();
    viewport?.querySelector<HTMLElement>('[data-limit="'+index+'"]')?.focus();
  }
  function stepMarker(e:KeyboardEvent,index:number){
    const last=markers.size-1;
    const next=({ArrowDown:index+1,ArrowRight:index+1,ArrowUp:index-1,ArrowLeft:index-1,Home:0,End:last} as Record<string,number>)[e.key];
    if(next===undefined)return;
    e.preventDefault();
    viewport?.querySelector<HTMLElement>('[data-marker="'+Math.min(last,Math.max(0,next))+'"]')?.focus();
  }
  let range=$derived.by(()=>{
    let low=Infinity,high=-Infinity;
    for(const row of shown?.cells??[])for(const cell of row){
      low=Math.min(low,cell.real);
      high=Math.max(high,cell.real);
    }
    return {low,high};
  });

  onMount(()=>{
    dialog.showModal();
    current=Math.max(0,donors.findIndex(d=>"id" in d && d.id===source?.id));
    selected=source?.active;
    method=mode??"axes";
    return ()=>{void invoke("close_donors");};
  });

  $effect(()=>{
    const active=pair;
    entries=[];
    loadingCandidates=!!active;
    if(!active)return;
    let ready=true;
    invoke<Candidate[]>("donor_candidates",{pair:active}).then(rows=>{
      if(ready){entries=rows;loadingCandidates=false;}
    }).catch(e=>{if(ready){error=String(e);loadingCandidates=false;}});
    return ()=>{ready=false;};
  });

  let refresh=$state(0);
  $effect(()=>{
    const pending=request;
    refresh;
    preview=undefined;
    limitIndex=0;
    focusedHold="";
    error="";
    if(!pending)return;
    let ready=true;
    invoke<Preview>("review_donor",{request:pending}).then(response=>{
      if(ready)preview=response;
    }).catch(e=>{if(ready)error=String(e);});
    return ()=>{ready=false;};
  });

  async function browse(){
    error="";busy=true;
    try {
      const result=await invoke<Loaded|{choices:string[];matches:boolean}|null>("open_donor",{id:grid.id});
      if(!result)return;
      const opened="choices" in result
        ? await pickDefinition(result.choices,index=>invoke<Loaded>("choose_donor",{index}),result.matches)
        : result;
      if(!opened)return;
      files=[...files,opened];
      selected=undefined;
      current=donors.length-1;
      page="Donor";
    }catch(e){error=String(e);}
    finally{busy=false;await tick();browseButton.focus();}
  }

  async function apply(){
    if(!count||busy||!request)return;
    error="";busy=true;
    try {
      const updated=await invoke<View>("apply_donor",{request});
      dialog.close();
      applied(updated);
    }catch(e){error=String(e);}
    finally{busy=false;}
  }
</script>

<dialog bind:this={dialog} aria-label="Review import" onclose={onClose} oncancel={e=>{if(busy)e.preventDefault();}}>
  <h2 title={grid.table+" — "+(grid.path||grid.name)}>Import into <span>{grid.table}</span> <bdi>{grid.name}</bdi></h2>
  <fieldset disabled={busy}>
    <div class="row">
      <select aria-label="Donor ROM" title={donors[current]?.path||donors[current]?.name} bind:value={current}
        onchange={()=>{selected=undefined;page="Donor";}}>
        {#each donors as d,i}
          <option value={i} title={d.path||d.name}>{d.name}</option>
        {/each}
      </select>
      <button bind:this={browseButton} onclick={browse}>Open donor BIN…</button>
    </div>
    <div class="row">
      <input type="search" placeholder="Find donor calibration" aria-label="Find donor calibration" bind:value={query}/>
      <select class="calibration" aria-label="Donor calibration" title={candidate?.name} aria-busy={loadingCandidates}
        value={candidate?.index} onchange={e=>selected=Number(e.currentTarget.value)}>
        {#each filtered as entry}
          <option value={entry.index}>{entry.name} · {entry.cols}×{entry.rows}{!entry.compatible?" — incompatible":entry.rows>grid.y.length || entry.cols>grid.x.length?" — resample":""}</option>
        {/each}
      </select>
    </div>
    <div class="row">
      <select aria-label="Import mode" bind:value={method}>
        <option value="axes" disabled={partial}>Values + axes</option>
        <option value="resample">Keep current axes (resample)</option>
        <option value="exact">Exact breakpoints</option>
      </select>
      {#if selection && grid.x.length*grid.y.length>1}
        <label title="Only the selected destination values will be imported. Current axes are retained.">
          <input type="checkbox" bind:checked={partial} onchange={e=>{if(e.currentTarget.checked && method==="axes")method="exact";}}/> Selected cells only</label>
      {/if}
      <button onclick={()=>refresh++}>Refresh preview</button>
    </div>
  </fieldset>
  <div class="pages">
    {#each ["Donor","Current","Result","Difference"] as name}
      <button disabled={busy} aria-pressed={page===name} onclick={()=>page=name}>{name}</button>
    {/each}
    {#if shown}<small title={shown.unit}>{shown.unit}</small>{/if}
    {#if shown}<StudioZoom {viewport} layer={page} {font} content={[shown,compact]}/>{/if}
  </div>
  <div class="preview" class:compact bind:this={viewport} aria-busy={loadingCandidates || (!!request && !preview && !error)}>
    {#if shown}
      <table aria-label={page}>
        <thead><tr><th scope="col" title={shown.unit}></th>
          {#each shown.x as value,c}<th title={changes?.get("X,0,"+c)??String(value.real)} class:changed={page==="Result"&&value!==grid.x[c]}>{columns[c]}</th>{/each}
        </tr></thead>
        <tbody>
          {#each shown.cells as row,r}
            <tr><th class:changed={page==="Result"&&shown.y[r]!==grid.y[r]} title={changes?.get("Y,"+r+",0")??String(shown.y[r].real)}>{rows[r]}</th>
              {#each row as cell,c}
                {@const before=grid.cells[r]?.[c]}
                {@const delta=page==="Difference"}
                {@const index=r*grid.x.length+c}
                {@const hold=holds.get(index)}
                {@const limit=limits.get(index)}
                {@const marker=markers.get(index)}
                {@const note=[hold?"Held at donor edge · "+hold.description:"",limit!==undefined&&plan?"Limited · "+limitText(plan.limited[limit]):""].filter(Boolean).join(" · ")}
                {@const value=delta?compareValue(cell.real,before.real,false):cell.text}
                {@const detail=changes?.get(["Cell",r,c].join())??(delta?value:String(cell.real))}
                <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (One tab stop for marked limits and held points, arrows move between them.) -->
                <td style={colors?(delta?details.style(cell.real-before.real):heat(cell.real,range.low,range.high,paletteName)):""}
                  title={note?note+" · "+detail:detail}
                  aria-label={note?value+" · "+note:undefined} data-hold={hold?.index} data-limit={limit} data-marker={marker}
                  tabindex={marker===undefined?undefined:marker===0?0:-1}
                  onkeydown={e=>{if(marker!==undefined)stepMarker(e,marker);}}
                  onfocus={()=>{focusedHold=hold?.description??"";if(limit!==undefined)limitIndex=limit;}} onblur={()=>focusedHold=""}
                  class:changed={page==="Result" && cell!==before}>{value}</td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </div>
  <div class="report" role="status">
    {#if error||preview?.error}<span class="error">{error||preview?.error}</span>
    {:else if plan}
      {#if activeLimit}
        <div class="limit">⚠ {plan.limited.length} limited · R{Math.floor(activeLimit.index/grid.x.length)+1} C{activeLimit.index%grid.x.length+1} · {limitText(activeLimit)}</div>
      {/if}
      {count} changed {count===1?"cell":"cells"} ({axes} axis {axes===1?"cell":"cells"}) · {plan.rounded} rounded for storage
      {#if method==="axes"}<div>Repeated final rows {plan.padding[0]} · columns {plan.padding[1]}</div>{/if}
      {#if method==="resample"}
        <div class:marked={holds.size>0}>{plan.outside} held at the edge · {focusedHold || "Linear interpolation · Axes unchanged"}</div>
      {/if}
      {#if plan.shared.length}<div>Also changes {plan.shared.join(", ")}</div>{/if}
    {:else if !pair}Choose a donor BIN to preview its calibrations.
    {:else if loadingCandidates}Loading donor calibrations…
    {:else if !candidate}No matching donor calibration.
    {:else}Preparing preview…{/if}
  </div>
  <div class="actions">
    {#if plan && activeLimit}
      <div class="limits">
        <button aria-label="Previous limited cell" title="Previous limited cell" disabled={busy} onclick={()=>showLimit(-1)}>‹</button>
        <span>{limitIndex+1}/{plan.limited.length}</span>
        <button aria-label="Next limited cell" title="Next limited cell" disabled={busy} onclick={()=>showLimit(1)}>›</button>
      </div>
    {/if}
    <button disabled={busy} onclick={()=>dialog.close()}>Cancel</button>
    <button class="primary" disabled={busy||!count} onclick={apply}>{count?"Import "+count+(activeLimit?" with limits":count===1?" change":" changes"):"Apply import"}</button>
  </div>
</dialog>

<style>
  dialog {width:62em;max-width:95vw;height:min(48em,94dvh);max-height:94dvh;padding:var(--space-3)}
  dialog[open] {display:grid;grid-template-columns:minmax(0,1fr);grid-template-rows:max-content minmax(3em,auto) auto minmax(5.4em,1fr) max-content auto}
  h2 {display:flex;gap:var(--space-2);white-space:nowrap;overflow:hidden}
  h2 span,bdi {overflow:hidden;text-overflow:ellipsis}
  bdi,select[aria-label="Donor ROM"] option {direction:rtl;text-align:left}
  fieldset {border:0;min-width:0;margin:0;padding:0;overflow:auto}
  .row,.pages {display:flex;align-items:center;gap:var(--space-2);margin:var(--space-2) 0}
  button,select,input[type=search]{min-height:var(--control-sm)}
  input,select {min-width:0;flex:1 1 0;text-overflow:ellipsis}
  .calibration {flex-grow:2}
  input {padding:var(--space-1) var(--space-2);background:var(--control);color:inherit;border:1px solid var(--line);border-radius:4px;font:inherit}
  .row label{margin:0;white-space:nowrap;display:inline-flex;align-items:center;gap:var(--space-1);min-height:var(--control-sm)}
  .row input[type=checkbox]{vertical-align:middle;accent-color:var(--accent)}
  .pages {flex-wrap:wrap;white-space:nowrap;gap:var(--space-1)}
  .pages small {flex:1 1 6em;min-width:0;overflow:hidden;text-overflow:ellipsis;color:var(--dim)}
  .pages button{flex:none;background:transparent;border:0;border-bottom:2px solid transparent;border-radius:0;color:var(--dim)}
  .pages button[aria-pressed=true]{border-color:var(--accent);color:var(--text)}
  .preview {background:var(--bg);border:1px solid var(--line);overflow:auto;height:100%;max-height:45dvh;min-height:0;contain:size}
  table {white-space:nowrap;overflow-wrap:normal;border-spacing:0}
  th:first-child {width:1px;min-width:0}
  td,th {min-width:2.8em;padding:0 .36em;height:2em;border:solid var(--bg);border-width:0 1px 1px 0;user-select:text}
  .compact td,.compact th {height:1.6em;padding:0 .3em}
  .changed {text-decoration:underline}
  td[data-marker] {scroll-margin:2.2em 5em}
  td[data-hold],.compact td[data-hold] {padding-left:1.2em}
  td[data-hold]::before,.marked::before {content:"";display:inline-block;width:.42em;height:.42em;background:currentColor;transform:rotate(45deg)}
  td[data-hold]::before {position:absolute;left:.4em;top:calc(50% - .21em);pointer-events:none}
  td[data-limit],.compact td[data-limit] {padding-right:1.1em}
  td[data-limit]::after {content:"!";font-weight:800;position:absolute;right:.32em}
  td[data-marker]:focus {outline:2px solid var(--ink,var(--text));outline-offset:-2px}
  .limit {color:var(--warn);font-variant-numeric:tabular-nums}
  .limits {display:flex;align-items:center;gap:var(--space-1);margin-right:auto;font-variant-numeric:tabular-nums}
  .limits button {min-width:var(--control-sm);padding-inline:var(--space-1)}
  .marked::before {margin:0 var(--space-2) 0 var(--space-1);vertical-align:middle}
  .report {margin-top:var(--space-2);max-height:7em;overflow:auto;user-select:text}
  .error {color:var(--increase)}
  @media(max-height:30rem), (max-width:35rem){
    dialog {padding:var(--space-2)}
    dialog[open] {grid-template-rows:auto minmax(2.4em,auto) auto minmax(4.8em,1fr) auto auto}
    h2 {font-size:1em;padding:0;background:none}
    .row,.pages,.report,.actions {margin:var(--space-1) 0 0}
    .pages {margin-bottom:var(--space-1)}
    h2 span {max-width:36%;flex-shrink:0}
    h2 bdi {flex:1;min-width:0}
    .pages button {flex:1}
    .row:has(label){flex-wrap:wrap}
    .row:has(label) select{flex-basis:40%}
    .pages button {padding:var(--space-1) var(--space-2)}
    .report {max-height:12dvh}
    .row {margin-block:var(--space-1)}
    .preview {min-height:0}
    td,th {height:1.6em}
  }
</style>
