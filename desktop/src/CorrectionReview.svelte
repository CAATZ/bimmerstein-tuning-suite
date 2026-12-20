<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { applyPreview, type Review } from "./analysis";
  import type { CorrectionMessage } from "./logger";
  import type { View } from "./document";
  import {scaleLabels} from "./numeric";

  let {view,request,previousRevision,applied,done}:{
    previousRevision?:number;
    view:View; request:CorrectionMessage; applied:(next:View)=>void; done:()=>void;
  }=$props();
  const repeated=$derived(previousRevision!==undefined);
  const address=$derived(view.tables[view.active]?.address);
  let dialog:HTMLDialogElement;
  let busy=$state(true);
  let error=$state("");
  let review=$state.raw<Review>();
  let destination=$state("");
  let confirmed=$state(false);
  const limits=$derived(new Map(review?.preview.limited.map(cell=>[cell.index,cell])));
  const needsConsent=$derived(request.kind==="injector" && limits.size>0);
  const changed=$derived(review?.preview.changed ?? 0);
  const canApply=$derived(!busy && !error && changed>0 && (!needsConsent || confirmed) && !review?.preview.blocked);
  const changes=$derived(review?.preview.values.flatMap((after,i)=>{
    const before=review!.preview.source[i];
    const limited=limits.get(i);
    return before===after && !limited ? [] : [{i,before,after,limited}];
  }) ?? []);
  const outside=$derived(new Set(review?.preview.marked));
  const fmt=(v:number)=>Number(v.toPrecision(8));
  onMount(()=>{
    dialog.showModal();
    void propose();
  });
  async function propose(){
    const {id,revision,table}=view;
    busy=true; error=""; confirmed=false;
    try{
      review=await invoke<Review>("preview_correction",{id,revision,table,source:request.source,
        request:{...request.request,destination:destination || null}});
    }catch(e){error=String(e);}
    finally{busy=false;}
  }
  async function apply(){
    if(!review || !canApply)return;
    busy=true;
    try{
      const next=await applyPreview(view,review.token);
      applied(next);
      dialog.close();
    }catch(e){error=String(e);}
    finally{busy=false;}
  }
</script>

<dialog aria-label="Review correction" bind:this={dialog} onclose={done} oncancel={e=>{if(busy)e.preventDefault();}}>
  <h2>{request.kind==="maf"?"MAF":"Injector"} correction · {view.table}</h2>
  <div class="content" aria-busy={busy}>
    <p class="copyable"><strong>{view.name}</strong> · revision {view.revision}
      {#if address!=null} · 0x{address.toString(16).toUpperCase()}{/if}
    </p>
    {#if view.path}<p class="path copyable">{view.path}</p>{/if}
    {#if request.source.interval}
      <p>Recording rows {request.source.interval.first+1}–{request.source.interval.last+1}</p>
    {/if}
    {#if error}
      <p class="failed" role="alert">{error}</p>
      {#if !review && (destination || error.startsWith("Unrecognized table name"))}
        <div class="mapping">
          <label>Role for this table ({view.unit})
            <select bind:value={destination}>
              <option value="">Choose a role…</option>
              {#if request.kind==="maf"}
                <option value="maf">MAF scaling · g/s or kg/hr</option>
              {:else}
                <option value="flow">Injector flow · cc/min</option>
                <option value="latency">Injector latency · ms</option>
              {/if}
            </select>
          </label>
          <button disabled={busy || !destination} onclick={propose}>Preview for this role</button>
        </div>
      {/if}
    {:else if review}
      <p>Logger samples · {changed} {changed===1?"change":"changes"} · {view.unit}</p>
      {#if limits.size}
        <p class="warning" role="status">{limits.size} {limits.size===1?"value":"values"} at the table limit. Compare Requested with Stored before applying.</p>
      {/if}
      {#each review.preview.warnings as warning}<p class="warning">{warning}</p>{/each}
      {#if repeated}
        <p role="alert">{request.kind==="maf"?"MAF":"Injector"} corrections were already applied to this table at revision {previousRevision}. Applying again can compound the adjustment.</p>
      {/if}
      {#if !changed}<p role="status">The stored values already match this table.</p>{/if}
      {#if review.preview.blocked}<p class="failed" role="alert">{review.preview.blocked}</p>{/if}
      <div class="review">
        <table>
          <thead><tr><th>Row, column</th><th>Current</th>{#if limits.size}<th>Requested</th><th>Stored</th>{:else}<th>Result</th>{/if}<th>Change</th></tr></thead>
          <tbody>{#each changes as change}
            {@const [before,after]=scaleLabels([change.before,change.after],8)}
            {@const pair=change.limited && scaleLabels([change.limited.requested,change.limited.stored],8)}
            <tr class:limited={!!pair} class:extrapolated={outside.has(change.i)}>
              <td>{Math.floor(change.i/view.x.length)+1}, {change.i%view.x.length+1}{outside.has(change.i)?" · Extrapolated":""}{pair?" · Limited":""}</td>
              <td>{before}</td>{#if limits.size}<td>{pair?.[0]??"—"}</td>{/if}<td>{pair?.[1]??after}</td><td>{fmt(change.after-change.before)}</td>
            </tr>
          {/each}</tbody>
        </table>
      </div>
    {/if}
  </div>
  {#if needsConsent && changed}
    <label class="consent"><input type="checkbox" disabled={busy} bind:checked={confirmed}/>I accept the stored injector {limits.size===1?"value":"values"} at the limit.</label>
  {/if}
  {#if busy}<p role="status">{review?"Applying correction…":"Calculating from logger samples…"}</p>{/if}
  <div class="actions">
    <button disabled={busy} onclick={()=>dialog.close()}>Cancel</button>
    <button class:primary={!repeated} class:destructive={repeated} disabled={!canApply} onclick={apply}>{repeated?"Apply again":"Apply correction"}</button>
  </div>
</dialog>

<style>
  dialog {width:44em;padding:var(--space-4)}
  dialog[open] {display:flex;flex-direction:column;gap:var(--space-3)}
  h2 {flex:none;background:none;color:var(--text);font-size:1.17em;font-weight:600;padding:0;
    max-height:2lh;white-space:normal;overflow-wrap:anywhere;overflow:auto}
  .content {min-width:0;min-height:0;overflow:auto}
  .review {overflow:visible;max-height:none}
  .actions {margin:0;flex:none}
  button {min-height:var(--control-md);padding-inline:var(--space-3)}
  p {margin:0 0 var(--space-2)}
  .warning,[role=alert]:not(.failed),tr.extrapolated td:first-child,tr.limited td:first-child,.consent {color:var(--warn)}
  .consent,.mapping{display:flex;align-items:center;gap:var(--space-2);flex:none}
  .mapping{flex-wrap:wrap;align-items:end}
  .mapping label{display:grid;gap:var(--space-1);min-width:0}
  .mapping select{min-width:0;min-height:var(--control-md)}
  .path{overflow-wrap:anywhere;color:var(--dim)}
  table {width:100%;font-variant-numeric:tabular-nums}
  td,th {padding-inline:var(--space-2);white-space:nowrap}
  td {user-select:text}
  th {position:sticky;top:0;background:var(--bar);font-family:var(--ui);font-size:1em}
</style>
