<script lang="ts">
  import {differenceLabel,fixedEven,preciseText} from "./numeric";
  import {gridFitLimit,studioAxis} from "./workspace";
  import { onMount } from "svelte";
  import StudioZoom from "./StudioZoom.svelte";
  import {studioCopy,type Preview} from "./analysis";
  import PreviewCopy from "./PreviewCopy.svelte";
  import { differenceScale, heat, palettes, type Palette } from "./document";

  let {proposal,layer,clearsResult,before,initialCursor,font,decimals,axisUnits,unit,colors,paletteName,light,done}:{
    initialCursor:number;
    proposal:{kind:"repair"|"smoothing";values:number[];limited:Preview["limited"]};layer:string;clearsResult:boolean;before:Pick<Preview,"values"|"x"|"y">;
    font:number;decimals:number;axisUnits:string;unit:string;colors:boolean;paletteName:Palette;light:boolean;
    done:(accepted:boolean)=>void;
  }=$props();
  let dialog:HTMLDialogElement, viewport=$state<HTMLDivElement>();
  let page=$state("Proposed");
  let cursor=$state(0);
  // Compare against the active layer before accepting the proposal.
  const changes=$derived(proposal.values.map((v,i)=>v-before.values[i]));
  const limits=$derived(new Map(proposal.limited.map(v=>[v.index,v])));
  function nextLimited(){
    const {index}=proposal.limited.find(v=>v.index>cursor)??proposal.limited[0];
    viewport?.querySelector<HTMLElement>('[data-cell="'+index+'"]')?.focus();
  }
  const count=$derived(changes.reduce((n,v)=>n+Number(v!==0),0));
  const difference=$derived(page==="Difference");
  const values=$derived(difference?changes:proposal.values);
  const low=$derived(Math.min(...values)), high=$derived(Math.max(...values));
  const extent=$derived(Math.max(-low,high));
  const delta=$derived(differenceScale(light,extent));
  const palette=$derived(difference?delta.stops:palettes[paletteName]);
  const columns=$derived(studioAxis(before.x)), rows=$derived(studioAxis(before.y));
  const display=(v:number)=>difference?differenceLabel(v,decimals):fixedEven(v,decimals);
  const precise=(v:number)=>preciseText(display(v),v);
  let copyMenu:ReturnType<typeof PreviewCopy>;
  onMount(()=>{
    cursor=initialCursor;
    dialog.showModal();
  });
</script>

<dialog bind:this={dialog} class:curve={!before.y.length} aria-labelledby="proposal-title" onclose={()=>done(dialog.returnValue==="apply")}>
  <h2 id="proposal-title">Review proposed {proposal.kind}</h2>
  <p>{clearsResult?"Updating Source clears Result and its local history. Cancel to keep both layers.":"Compare the values with "+layer+". Accepting changes updates only this working copy."}</p>
  {#if proposal.limited.length}
    {@const cell=limits.get(cursor)??proposal.limited[0]}
    <div class="limited"><button onclick={nextLimited}>{proposal.limited.length} limited</button>
      Point {cell.index+1} · Requested {Number(cell.requested.toPrecision(8))} → stored {cell.stored} {unit}
    </div>
  {/if}
  <div class="tabs-row">
    {#each ["Proposed","Difference"] as name}
      <button aria-pressed={name===page} onclick={()=>page=name}>{name}</button>
    {/each}
    {#if axisUnits}<span class="axis-units" title={axisUnits}>{axisUnits}</span>{/if}
    <span>{count} {count===1?"change":"changes"} to {layer}</span>
  </div>
  <div class="scroll" bind:this={viewport}>
    <table role="grid" aria-readonly="true" aria-label={page}
      oncontextmenu={e=>copyMenu.context(e)} onkeydown={e=>copyMenu.keys(e)}>
      <thead><tr><th scope="col" aria-label={axisUnits}></th>
        {#each before.x as x,c}<th class:crosshair={cursor%columns.length===c} title={String(x)}>{columns[c]}</th>{/each}
      </tr></thead>
      <tbody>
        {#each before.y.length?before.y:[0] as y,r}
          <tr><th scope="row" class:crosshair={rows.length>0 && Math.floor(cursor/columns.length)===r}
            title={before.y.length?String(y):""}>{rows[r]??""}</th>
            {#each before.x as _,c}
              {@const i=r*before.x.length+c}
              {@const v=values[i]}
              {@const text=display(v)}
              <td data-cell={i} class:limited={limits.has(i)} tabindex={i===cursor?0:-1} onfocus={()=>cursor=i} data-copy={preciseText(text,v)}
                style={colors?(difference?delta.style(v):heat(v,low,high,paletteName)):""}
                title={before.values[i]+" → "+proposal.values[i]+" "+unit}>
                {text}
              </td>
            {/each}
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  <div class="controls">
    <div class="range">
      {display(difference?-extent:low)}
      <span style:background={colors?"linear-gradient(to right,"+palette.join(",")+")":"var(--line)"}></span>
      {display(difference?extent:high)} {unit}
    </div>
    <StudioZoom {viewport} layer={page} {font} fitLimit={gridFitLimit} content={values}/>
  </div>
  <div class="actions">
    <PreviewCopy bind:this={copyMenu} label={page+" copy commands"} whole={()=>studioCopy(values.map(precise),before.x,before.y)}/>
    <button onclick={()=>dialog.close()}>Cancel</button>
    <button class="primary" onclick={()=>dialog.close("apply")}>Update {layer}</button>
  </div>
</dialog>

<style>
  .limited{color:var(--warn)}
  td.limited{outline:2px solid var(--warn);outline-offset:-2px}
  dialog {width:90em;max-width:95vw;height:60em;max-height:94dvh;padding:12px}
  dialog.curve {width:58em;height:22em}
  dialog[open] {display:grid;grid-template-rows:auto auto auto minmax(4em,1fr) auto auto;grid-template-columns:minmax(0,1fr);gap:var(--space-2)}
  h2 {font-weight:600;color:var(--text);font-size:1.2em;background:none;padding:0}
  p {margin:0;color:var(--dim)}
  .tabs-row,.controls,.range {display:flex;align-items:center;gap:var(--space-2)}
  .tabs-row button {min-height:var(--control-sm);background:transparent;border:0;border-radius:0;border-bottom:2px solid transparent;color:var(--dim)}
  .tabs-row button[aria-pressed=true]{border-color:var(--accent);color:var(--text)}
  .tabs-row,.controls {flex-wrap:wrap}
  .tabs-row span {margin-left:auto;color:var(--dim)}
  .axis-units {white-space:pre;overflow:hidden;text-overflow:ellipsis;flex:1;margin-inline:8px}
  th:first-child {min-width:0;width:1px}
  .scroll {border:1px solid var(--line);background:var(--bg)}
  table {border-spacing:0;margin-inline:auto}
  td,th {min-width:2.8em;height:2em;white-space:nowrap;padding:0 .36em;border:solid var(--bg);border-width:0 1px 1px 0}
  td:focus-visible {outline-color:var(--text);outline-offset:-3px;box-shadow:inset 0 0 0 4px var(--bg)}
  .range {flex:1 1 13em;font:.92em var(--mono);white-space:nowrap}
  .range span {flex:1;height:.65em}
  .actions {margin:0}
  .actions button {min-width:6em;min-height:var(--control-md)}
  @media(max-height:28rem) {
    dialog {padding:var(--space-2)}
    dialog[open] {gap:var(--space-1)}
    .tabs-row button {padding:var(--space-1) var(--space-2)}
  }
</style>
