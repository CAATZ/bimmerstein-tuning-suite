<script lang="ts">
  import type {ChartSource,ReferenceLayer} from "./chart";
  let {layer=$bindable(),editing=$bindable(),source,editable}:{
    layer:ReferenceLayer;editing:boolean;source?:ChartSource;editable:boolean;
  }=$props();
  $effect(()=>{
    if(!source && layer.startsWith("Source"))layer="Values";
    if(!editable || layer==="Delta" || layer==="Source delta")editing=false;
  });
</script>

<label class="chart-picker" title={"Reference layer · "+(source?.name||"Original uses the current revert point")}>
  <i aria-hidden="true" style="--icon:url(/icons/layers.svg)"></i>
  <select aria-label="Reference layer" bind:value={layer}>
    <option>Values</option><option value="Original">+ Original</option>
    <option value="Delta">Δ Original</option>
    {#if source}<option value="Source">+ {source.name}</option><option value="Source delta">Δ {source.name}</option>{/if}
  </select>
</label>
{#if editable}
  <button class="point-edit" aria-label="Edit points" aria-pressed={editing}
    disabled={layer==="Delta"||layer==="Source delta"} onclick={()=>editing=!editing}
    title={layer==="Delta"||layer==="Source delta"?"Choose a value layer to edit points":"Edit points · Drag vertically to edit one point. Esc cancels."}>
    <i aria-hidden="true" style="--icon:url(/icons/edit-points.svg)"></i><span>Edit points</span>
  </button>
{/if}
<style>
  button {flex:none;min-height:var(--control-sm);white-space:nowrap;padding-block:0}
  button:enabled{color:var(--text)}
  button[aria-pressed=true]{box-shadow:inset 0 -2px var(--accent)}
</style>
