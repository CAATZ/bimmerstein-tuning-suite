<script lang="ts">
  let {recent,open,manage,pick,logger,library,disabled}:{
    recent:string[];open:()=>void;manage:()=>void;pick:(index:number)=>void;logger:()=>void;library:boolean;disabled:boolean;
  }=$props();
</script>
<section aria-label="Welcome">
  <div class="top">
    <h1>BimmerStein</h1>
    <p>Tuning Suite</p>
  </div>
  <div class="actions">
    <button class="primary" {disabled} onclick={open}><i style:--icon="url('/icons/open.svg')"></i>Open ROM…</button>
    <button {disabled} onclick={manage}>Definitions…</button>
    <button {disabled} onclick={logger}>Open Logger</button>
  </div>
  <p>{library?"Drop a ROM here or press Ctrl+O. Open a parameter in the ROM tree to start editing.":"Choose Open ROM to add an XML or XDF definition, then select your ROM file."}</p>
  {#if recent.length}
    <h2>Recent files</h2>
    <div class="recent">
      {#each recent as path,index}
        {@const parts=path.split(/[\\/]/)}
        <button {disabled} title={path} onclick={()=>pick(index)}>
          <i style:--icon="url('/icons/rom.svg')"></i>
          <span>{parts.at(-1)}</span><small>{parts.slice(0,-1).join("\\")}</small>
        </button>
      {/each}
    </div>
  {/if}
</section>
<style>
  section{height:100%;padding:clamp(.6em,6%,4em);overflow:auto;scrollbar-width:thin}
  .top{padding-left:1em;border-left:3px solid var(--accent)}
  h1,p,h2{margin:0}
  h1{font-weight:600;font-size:clamp(1.35em,4vw,2.15em);letter-spacing:-.025em}
  h2{margin:1.6em 0 .5em;color:var(--dim);font-size:1em;font-weight:500}
  p,small{color:var(--dim)}
  .actions{margin:var(--space-6) 0 var(--space-2);justify-content:flex-start}
  .actions button {min-height:var(--control-md)}
  .recent{display:grid;max-width:58em}
  .recent button{display:grid;grid-template-columns:auto 1fr;gap:var(--space-1) var(--space-2);background:none;border:0;text-align:left;padding:var(--space-2);min-width:0}
  .recent i{grid-row:span 2;color:var(--dim)}
  .recent span,.recent small{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .recent small{font-size:.92em;direction:rtl}
  .recent button:enabled:hover{background:var(--bar)}
</style>
