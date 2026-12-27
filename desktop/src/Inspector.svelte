<script lang="ts">
  import {invoke} from "@tauri-apps/api/core";
  import {selectionStats} from "./selection";
  import {editSteps} from "./edit-steps";
  import {description,label} from "./workspace";
  import { hex, read, type Area, type View, type Position } from "./document";
  let {grid,pos,flagBit,compare,sourceDelta,detailText,selection,raw:rawMode,openTable,overlay,metadataOnly,editing,busy,cancel}:{
    selection:Area|null;raw:boolean;flagBit?:number;openTable:(index:number)=>void;
    grid:View; pos:Position; compare?:View; sourceDelta?:string; detailText?:string; metadataOnly:boolean; editing:boolean; busy:boolean; cancel:()=>void;
    overlay:({id:string|null; sample?:number}|null)[];
  }=$props();
  const cell=$derived(pos.row!==null && pos.col!==null);
  const value=$derived(grid && read(grid,pos));
  const word=$derived(grid?.flags?.length?grid.word:undefined);
  const bitByte=$derived.by(()=>{
    if(!word || flagBit===undefined)return;
    const byte=Math.floor(flagBit/8);
    return word.offsets[word.endian==="big"?word.offsets.length-1-byte:byte];
  });
  const choice=$derived(grid?.choices.indexOf(value?.text) ?? -1);
  const detail=$derived(grid ? description(grid)||"Not provided by definition." : "—");
  const raw=$derived.by(()=>{
    if(!value)return "—";
    if(choice>=0)return grid.choice_bytes[choice];
    if(value.raw===null)return "—";
    const bits=value.raw<0?value.raw+2**(8*value.width):value.raw;
    return value.raw+" ("+hex(bits,value.width*2)+")";
  });
  const number=(v:number)=>Number(v.toPrecision(10));
  const delta=$derived(value && number(value.real-value.original_real));
  const stats=$derived(grid && selection && !metadataOnly && !grid.choices.length && (selection.left!==selection.right || selection.top!==selection.bottom)
    ? selectionStats(grid,selection,rawMode) : undefined);
  let shared=$state(false),history=$state(false);
  const at=$derived(grid && {id:grid.id,revision:grid.revision,table:grid.table});

  const unitAt=(view:View)=>pos.row===null?view?.x_unit:pos.col===null?view?.y_unit:view?.unit;
  const dataUnit=$derived(unitAt(grid));
</script>

<aside>
  <h2>Cell Inspector</h2>
  <dl>
    {#if word}
      <dt>Raw word</dt><dd>{metadataOnly?"—":"0x"+word.current}</dd>
      <dt>On disk</dt><dd>{metadataOnly?"—":"0x"+word.saved}</dd>
      <dt>Word address</dt><dd>{hex(word.definition_address)}</dd>
      <dt>File offset</dt><dd>{hex(word.offsets[0])}</dd>
      <dt>Width</dt><dd>{8*word.offsets.length} bits</dd>
      <dt>Endian</dt><dd>{word.endian||"—"}</dd>
      {#if bitByte!==undefined && flagBit!==undefined}
        <dt>Bit {flagBit}</dt><dd>Byte {hex(bitByte)} · mask {hex(2**(flagBit%8),2)}</dd>
      {/if}
    {:else}
    <dt>Real</dt><dd class="reading">{metadataOnly||!value?"—":label(value,false,cell?grid.step:0)}{!metadataOnly && dataUnit?" "+dataUnit:""}</dd>
    <dt title="Value at the last revert point">Original</dt><dd data-testid="original">{metadataOnly||!value?"—":label({...value,text:value.original,real:value.original_real},false,cell?grid.step:0)}</dd>
    {#if !metadataOnly && value && !grid.choices.length}
      <dt>Original raw</dt><dd>{value.original_raw??value.raw??"—"}</dd>
      <dt title="Change since the last revert point">{compare || detailText?"Local Δ":"Difference"}</dt><dd>{delta>0?"+":""}{delta} {dataUnit}</dd>
    {/if}
    {#if detailText && !metadataOnly}<dt>Overlay</dt><dd>{detailText}</dd>{/if}
    {#if compare && !metadataOnly}
      {@const reference=read(compare,pos)}
      <dt>Compare</dt><dd>{label(reference,rawMode,cell?compare.step:0)} {rawMode && reference.raw!==null?"raw":unitAt(compare)}</dd>
      {#if sourceDelta}
        <dt title="Active value minus the paired source">Source Δ</dt>
        <dd>{sourceDelta}</dd>
      {/if}
    {/if}
    {#if grid && cell && !metadataOnly && !grid.choices.length && !grid.word}
      {@const steps=editSteps(grid,rawMode)}
      <dt title="Requested increments before rounding and limits">Fine / coarse</dt>
      <dd>{steps.fine} / {steps.coarse} {steps.unit}</dd>
      {#if !rawMode}<dt title="Value of one stored count">Resolution</dt><dd>{steps.resolution} {steps.unit}</dd>{/if}
    {/if}
    <dt>Range</dt><dd>{!metadataOnly&&cell&&grid&&choice<0?(rawMode?grid.raw_range+" raw":(grid.range+" "+grid.unit).trim()):"—"}</dd>
    {/if}
  </dl>
  {#if grid}
    {#if stats && stats.count}
      <section data-testid="selection-stats">
        <h2>Selection · <span>{stats.count} {stats.count===1?"cell":"cells"}</span> {rawMode?"(raw)":grid.unit}</h2>
        <dl>
          <dt>Min / max</dt><dd>{number(stats.min)} / {number(stats.max)}</dd>
          <dt>Mean</dt><dd>{number(stats.mean)}</dd>
          <dt>Sum</dt><dd>{number(stats.sum)}</dd>
        </dl>
      </section>
    {/if}
    {#if overlay.some(Boolean)}
      <h2>Logger · nearest breakpoint</h2>
      <dl>{#each overlay as item,i}{#if item}
        <dt>{item.id}</dt><dd>{#if item.sample===undefined}No matching unit{:else}{item.sample} {[grid.unit,grid.x_unit,grid.y_unit][i]}{/if}</dd>
      {/if}{/each}</dl>
    {/if}
  {/if}
  <dl class="metadata-list">
    {#if !word}
      <dt>Raw</dt><dd>{metadataOnly?"—":raw}</dd>
      <dt>Address</dt><dd>{value?.definition_address==null?"—":hex(value.definition_address)}</dd>
      <dt>File offset</dt><dd>{value?.address==null?"—":hex(value.address)}</dd>
      <dt>Scaling</dt><dd>{cell&&grid&&choice<0?grid.scale:"—"}</dd>
      <dt>Endian</dt><dd>{value?.endian||"—"}</dd>
    {/if}
    <dt>Description</dt><dd class="note" title={detail}>{detail}</dd>
  </dl>
  {#if grid}
    <details bind:open={history}>
      <summary>Edit history · {grid.undo_depth}</summary>
      {#if history}
        {#await invoke<[string,number][]>("history",at) then list}
          <ol reversed>{#each list as [name,count]}<li>{name} · {count} {count===1?"byte":"bytes"}</li>
            {:else}No edits to undo.{/each}</ol>
        {:catch message}<p>{String(message)}</p>{/await}
      {/if}
    </details>
    {#if !metadataOnly && value?.address!=null}
      <details bind:open={shared}>
        <summary>Shared storage</summary>
        {#if shared}
          {#await invoke<number[]>("shared_tables",{...at,...pos}) then list}
            {#each list as index}
              <button disabled={busy||editing} onclick={()=>openTable(index)}>{grid.tables[index]?.name}</button>
            {:else}No other parameters use these bytes.{/each}
          {:catch message}<p>{String(message)}</p>{/await}
        {/if}
      </details>
    {/if}
    {#if grid.external}
      {#if grid.warnings.length}<details><summary>{grid.warnings.length} definition warnings</summary>
        {#each grid.warnings as warning}<p>{warning}</p>{/each}
      </details>{/if}
    {/if}
    {#if editing}<p>Draft · Enter to apply, Esc to cancel</p>{/if}
    {#if grid.checkpoints.includes(grid.active)}
      <p>{grid.since_checkpoint.includes(grid.active)?"Changed since revert point":"At revert point"} · {grid.dirty_tables.includes(grid.active)?"Unsaved":"Matches disk"}</p>
    {:else if !metadataOnly && (word?word.current!==word.saved:value.change)}<p>● Changed from Original</p>{/if}
    {#if editing}<button disabled={busy} onclick={cancel}>Cancel edit</button>{/if}
  {/if}
</aside>
<style>
  .reading {font-size:1.25em;font-weight:700}
  .metadata-list {margin-top:var(--space-4)}
  summary {cursor:pointer;min-height:var(--control-sm);padding:var(--space-1) 0;color:var(--link)}
  ol{padding-left:1.75em}
  button{max-width:95%;white-space:normal}
  section{margin-top:var(--space-4)}
  section h2{height:auto}
</style>
