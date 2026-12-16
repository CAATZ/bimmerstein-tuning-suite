<script lang="ts">
  import { hex, type View } from "./document";
  import { description } from "./workspace";

  let {view}: {view: View}=$props();
  const entry=$derived(view.tables[view.active]);
  const address=$derived(view.cells[0][0].definition_address);
  const detail=$derived(description(view));
</script>

<div class="heading">
  <h1 title={view.table}>{view.table}</h1>
  <div class="tags">
    {#if entry.category}<span title={entry.category}>{entry.category}</span>{/if}
    <span>{entry.kind==="Scalar"?"1D":entry.kind}</span>
    {#if address!=null}<span title="Definition storage address">ADDR {hex(address)}</span>{/if}
    {#if entry.level>1}<span>LVL {entry.level}</span>{/if}
    {#if entry.locked}<i role="img" aria-label="Locked" title="Locked by the definition" style:--icon="url('/icons/lock.svg')"></i>{/if}
  </div>
</div>
{#if detail}
  <!-- The description scrolls independently and is the initial keyboard target in Qt. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="summary" role="region" aria-label="Table description" tabindex="0" title={detail}>{detail}</div>
{/if}
