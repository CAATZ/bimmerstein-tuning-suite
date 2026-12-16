<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { tick } from "svelte";
  import {hex,type View} from "./document";

  let { docs,level,show }:{docs:View[];level:number;show:(doc:View,index:number)=>void}=$props();
  let dialog:HTMLDialogElement;
  let input:HTMLInputElement;
  let list:HTMLDivElement;
  let query=$state(""), current=$state(0);
  let descriptions=$state.raw<string[][]>([]);
  let loading=$state(false);
  let pendingEnter=false;
  let generation=0;
  let active=$state(false);
  // Same subsequence score as the Qt palette. Prefer consecutive letters and word starts.
  function score(q:string,label:string){
    const text=label.toLowerCase();
    let last=-2, points=0;
    for(const c of q){
      const i=text.indexOf(c,last+1);
      if(i<0)return null;
      points+=1+(i===last+1?2:0)+(i===0 || " _-/():.".includes(text[i-1])?3:0);
      last=i;
    }
    return points/(1+text.length/50);
  }
  const results=$derived.by(()=>{
    if(!active)return [];
    const q=query.toLowerCase();
    const hits=[];
    for(const doc of docs)for(const [index,table] of doc.tables.entries()){
      if(table.hidden || table.level>level)continue;
      if(!q){
        hits.push({doc,index,table,rank:0});
        if(hits.length===50)return hits;
        continue;
      }
      const name=score(q,table.name);
      const other=name===null?(score(q,table.category)??(table.address==null?null:score(q,hex(table.address)))??score(q,descriptions[doc.id]?.[index]??"")):null;
      if(name===null && other===null)continue;
      hits.push({doc,index,table,rank:name!==null?name+10:(other??0)/2});
    }
    return hits.sort((a,b)=>b.rank-a.rank).slice(0,50);
  });

  function resetSelection(){
    pendingEnter=false;
    current=0;
    list.scrollTop=0;
  }
  function onClose(){
    // A queued close can arrive after Ctrl+K has reopened the dialog.
    if(dialog.open)return;
    active=false;
    descriptions=[];
  }
  export async function open(){
    const request=++generation;
    query="";active=true;
    loading=true;
    dialog.showModal();
    input.focus();
    resetSelection();
    try{
      const loaded=await invoke<string[][]>("table_descriptions");
      if(!dialog.open || request!==generation)return;
      descriptions=loaded;
      if(pendingEnter)pick(current);
    }finally{
      if(request===generation)loading=false;
    }
  }
  function pick(i:number){
    const hit=results[i];
    if(!hit)return;
    dialog.close();
    show(hit.doc,hit.index);
  }
  async function keys(e:KeyboardEvent){
    if(e.isComposing)return;
    if(e.key==="Enter"){
      e.preventDefault();
      if(loading && !results.length)pendingEnter=true;
      else pick(current);
      return;
    }
    if(e.key!=="ArrowDown" && e.key!=="ArrowUp")return;
    e.preventDefault();
    current=Math.max(0,Math.min(results.length-1,current+(e.key==="ArrowDown"?1:-1)));
    await tick();
    list.children[current]?.scrollIntoView({block:"nearest"});
  }
</script>

<dialog aria-label="Go to Table" bind:this={dialog} onclose={onClose}>
  <header>
    <input bind:this={input} bind:value={query} placeholder="Go to Table…" aria-label="Go to Table"
      role="combobox" aria-controls="jumps" aria-expanded="true" aria-autocomplete="list"
      aria-activedescendant={results.length?"jump-"+current:undefined} oninput={resetSelection} onkeydown={keys}/>
    <button aria-label="Close" title="Close (Esc)" onclick={()=>dialog.close()}>
      <svg width="16" height="16" viewBox="0 0 16 16" stroke="currentColor" stroke-width="1.75" aria-hidden="true">
        <path d="M3 3l10 10M13 3L3 13"/>
      </svg>
    </button>
  </header>
  <div id="jumps" role="listbox" aria-label="Tables" bind:this={list}>
    {#each results as hit,i}
      <button role="option" id={"jump-"+i} aria-selected={i===current} tabindex="-1"
        title={hit.table.name+" — "+(hit.doc.path||hit.doc.name)} onclick={()=>pick(i)}>
        {hit.table.name} — {hit.table.category||"?"} · {hit.doc.name}
      </button>
    {:else}<p role="status">{loading?"Searching descriptions…":docs.length?"No matching tables":"Open a ROM to find a table."}</p>{/each}
  </div>
</dialog>

<style>
  dialog {width:40em; padding:1px; overflow:hidden}
  header {gap:var(--space-1);background:var(--control);padding:0 var(--space-1) 0 0}
  header button {display:inline-flex;align-items:center;justify-content:center;width:var(--control-md);height:var(--control-md);padding:0;border:0}
  input {flex:1;min-width:0;font:inherit;color:inherit;background:var(--control);border:0;padding:var(--space-2) var(--space-3)}
  div {overflow:auto; max-height:min(52dvh,26em)}
  div button {display:block;width:100%;min-height:var(--control-md);border:0;text-align:left;padding:var(--space-2) var(--space-3);background:none;overflow-wrap:anywhere}
  button[aria-selected=true] {color:inherit; background:color-mix(in srgb,var(--accent) 18%,var(--panel)); box-shadow:inset 3px 0 var(--accent)}
  p {margin:.8em; color:var(--dim)}
</style>
