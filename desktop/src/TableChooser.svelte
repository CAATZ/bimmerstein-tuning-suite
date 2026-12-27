<script lang="ts">
  import {onMount} from "svelte";
  import type {View} from "./document";

  let {docs,grid,pick,onClose}:{
    docs:View[];grid:View;pick:(id:number,index:number)=>void;onClose:()=>void
  }=$props();
  let box:HTMLDialogElement;
  let all=$state(false), query=$state(""), selected=$state("");
  const groups=$derived(docs.map(doc=>({
    doc,entries:doc.tables.flatMap((t,index)=>{
      if(t.hidden || t.kind==="Switch" || !(t.name+" "+(t.section??"")).toLowerCase().includes(query.trim().toLowerCase()))return [];
      const current=doc.id===grid.id && index===grid.active;
      return [{key:doc.id+":"+index,label:t.name+(current?" (current)":""),
        disabled:current || !all && (t.rows!==grid.y.length || t.cols!==grid.x.length)}];
    })
  })));
  const rows=$derived(docs.reduce((sum,d)=>sum+1+d.tables.length,0));
  const valid=$derived(groups.some(g=>g.entries.some(e=>e.key===selected && !e.disabled)));
  function accept(){
    if(!valid)return;
    const [id,index]=selected.split(":").map(Number);
    pick(id,index);
    box.close();
  }
  onMount(()=>box.showModal());
</script>

<dialog bind:this={box} aria-label="Compare to table" onclose={onClose} style:height={Math.min(38.33,12+rows*1.75)+"em"}>
  <form onsubmit={e=>{e.preventDefault();accept();}}>
    <strong title={grid.table+" — "+(grid.path||grid.name)}>Compare ‘{grid.table}’ in {grid.name} to…</strong>
    <small>Choose a table from this BIN or another open BIN. Cells match by position. Check the breakpoints. If units differ, only source values are shown.</small>
    <input type="search" aria-label="Filter tables" placeholder="Filter tables" bind:value={query}/>
    <select size="12" aria-label="Open ROM tables" bind:value={selected} ondblclick={accept}>
      {#each groups as {doc,entries}}
        {#if entries.length}
          <optgroup label={doc.name} title={doc.path}>
            {#each entries as item}
              <option value={item.key} disabled={item.disabled} title={item.label}>{item.label}</option>
            {/each}
          </optgroup>
        {/if}
      {/each}
    </select>
    <div>
      <label><input type="checkbox" bind:checked={all}/> Show all shapes</label>
      <button class="primary" disabled={!valid}>OK</button>
      <button type="button" onclick={()=>box.close()}>Cancel</button>
    </div>
  </form>
</dialog>

<style>
  dialog {width:50em}
  form {height:100%;display:grid;grid-template-rows:auto auto auto minmax(6em,1fr) auto;gap:.67em}
  strong {white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  select,input {min-width:0}
  select {height:100%;padding:.25em;overflow:auto}
  option,optgroup {padding:.17em .5em;background:var(--panel);color:var(--text)}
  option:disabled {color:var(--dim)}
  option:checked:enabled {background:var(--accent);color:var(--bg)}
  div,label {display:flex;align-items:center;gap:.5em;flex-wrap:wrap}
  label {margin:0 auto 0 0}
  button {min-width:5.5em}
</style>
