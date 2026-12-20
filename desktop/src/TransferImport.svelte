<script lang="ts">
  import {tick} from "svelte";
  import {catalog,type Transfer} from "./analysis";

  let dialog:HTMLDialogElement;
  let proposal=$state.raw<ReturnType<typeof catalog>>();
  let replace=$state(false);
  const selected=$derived(proposal?.records.filter(item=>replace || !proposal!.replacements.has(item.id))??[]);

  // Both entry points import into a working list. Saving a profile remains separate.
  export async function review(text:string,current:Transfer[]):Promise<Transfer[]|null>{
    const parsed=catalog(text,current);
    if(!parsed.records.length && !parsed.issues.length)
      throw new Error("This catalog contains no MAF transfers.");
    proposal=parsed;
    replace=false;
    await tick();
    dialog.returnValue="";
    dialog.showModal();
    await new Promise<void>(resolve=>dialog.addEventListener("close",()=>resolve(),{once:true}));
    const result=dialog.returnValue==="import" && selected.length?selected:null;
    proposal=undefined;
    return result;
  }
</script>

<dialog aria-label="Review transfer import" bind:this={dialog}>
  {#if proposal}
    {@const {records,issues,duplicates,replacements}=proposal}
    <h2>Review transfer import</h2>
    <div class="content">
      <p role="status" class:warning={!!issues.length}>{records.length} valid · {issues.length-duplicates} invalid · {duplicates} duplicate IDs</p>
      {#if !records.length}
        <p>There are no usable transfers. Check the skipped rows and try again.</p>
      {:else}
        <p>Import updates the working list. Save in the transfer manager to keep changes.</p>
        {#if replacements.size}
          <label class="warning"><input type="checkbox" bind:checked={replace}/>Replace {replacements.size} existing {replacements.size===1?"transfer":"transfers"} with matching IDs</label>
        {/if}
        <details open={records.length<=10}>
          <summary>{selected.length} selected · {records.length-selected.length} kept from the current list</summary>
          <ul>{#each records as row}
            <li><b>{replacements.has(row.id)?replace?"Replace":"Keep current":"Add"}</b> · {row.display_name} · {row.id} · {row.default_tube_diameter_in} in</li>
          {/each}</ul>
        </details>
      {/if}
      {#if issues.length}
        <details open>
          <summary>Skipped rows · {issues.length}</summary>
          <ul>{#each issues as issue}
            <li>Row {issue.row}{issue.id?" · "+issue.id:""} · {issue.reason}</li>
          {/each}</ul>
        </details>
      {/if}
    </div>
    <div class="actions">
      <button onclick={()=>dialog.close()}>Cancel</button>
      <button class="primary" disabled={!selected.length} onclick={()=>dialog.close("import")}>Import {selected.length}</button>
    </div>
  {/if}
</dialog>

<style>
  dialog{width:min(40em,94vw);max-height:90dvh;padding:var(--space-3)}
  dialog[open]{display:flex;flex-direction:column;gap:var(--space-2)}
  h2{font-size:1.15em;font-weight:600;background:none;color:var(--text);padding:0}
  .content{min-height:0;overflow:auto;overflow-wrap:anywhere}
  .warning{color:var(--warn)}
  p,details,label{margin:0 0 var(--space-2)}
  label{display:flex;align-items:center;gap:var(--space-2)}
  summary,li{padding:var(--space-1) var(--space-2)}
  summary{background:var(--panel);cursor:pointer}
  ul{margin:0;list-style:none;padding:0}
  li{border-bottom:1px solid var(--line);user-select:text}
  .actions{flex:none;margin:0}
  button{min-height:var(--control-md);padding-inline:var(--space-3)}
</style>
