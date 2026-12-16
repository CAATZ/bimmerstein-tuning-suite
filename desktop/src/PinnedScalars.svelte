<script lang="ts">
  import {onMount} from "svelte";
  import {invoke} from "@tauri-apps/api/core";
  import type {View, Value} from "./document";
  import {label} from "./workspace";
  let {doc,indices,commit,close,open}:{
    doc:View;indices:number[];commit:(index:number,text:string|null)=>Promise<void>;
    close:()=>void;open:(index:number)=>void;
  }=$props();
  type Row={index:number;name:string;unit:string;value:Value;original:string;text:string;undo:boolean};
  let dialog:HTMLDialogElement;
  let rows=$state<Row[]>([]), busy=$state(false), error=$state("");
  let drafts=$state<Record<number,string>>({});
  export function canLeave(){
    if(busy)return false;
    const i=Object.keys(drafts)[0];
    if(i===undefined)return true;
    error="Unapplied value. Press Enter to set it or Escape to cancel.";
    dialog.querySelector<HTMLInputElement>('[data-draft="'+i+'"]')?.focus();
    return false;
  }
  export function requestClose(){if(canLeave())dialog.close();}
  async function refresh(){
    const {id,revision}=doc;
    rows=await Promise.all(indices.map(async index=>{
      const {cells,scalar:[unit,step,undo]}=await invoke<{cells:Value[][];scalar:[string,number,boolean]}>("window_table",{id,revision,index});
      const value=cells[0][0];
      return {index,name:doc.tables[index].name,unit,value,undo,text:label(value,false,step),
        original:label({...value,real:value.original_real,text:value.original},false,step)};
    }));
  }
  onMount(()=>{dialog.showModal();refresh().catch(e=>error=String(e));});
  async function apply(index:number,text:string|null){
    if(busy)return;
    error="";
    busy=true;
    try{
      await commit(index,text);
      delete drafts[index];
      await refresh();
    }catch(e){error=String(e);}
    finally{busy=false;}
  }
</script>

<dialog bind:this={dialog} aria-label="Pinned scalars" oncancel={e=>{if(!canLeave())e.preventDefault();}} onclose={close}>
  <header><h2>Pinned scalars</h2><span title={doc.path}>{doc.name}</span></header>
  <div class="list">
    <table>
      <thead><tr><th>Parameter</th><th>Value</th><th>Units</th><th>Original</th><th>Action</th></tr></thead>
      <tbody>
        {#each rows as row (row.index)}
          {@const i=row.index}
          <tr>
            <th><button disabled={busy} onclick={()=>canLeave()&&open(i)}>{row.name}</button></th>
            <td><input data-draft={i} disabled={!row.value.editable} aria-label={row.name} readonly={busy}
              class:dirty={doc.dirty_tables.includes(i)}
              value={drafts[i]??row.text} oninput={e=>{drafts[i]=e.currentTarget.value;error="";}}
              onkeydown={e=>{
                if(e.key==="Enter"){e.preventDefault();void apply(i,e.currentTarget.value);}
                if(e.key==="Escape" && drafts[i]!=null){e.preventDefault();delete drafts[i];error="";}
              }}/></td>
            <td>{row.unit}</td><td>{row.original}</td>
            <td>{#if drafts[i]!=null}
              <button disabled={busy} aria-label={"Set "+row.name} onclick={()=>apply(i,drafts[i])}>Set</button>
            {:else}
              <button disabled={busy||!row.undo} aria-label={"Undo "+row.name} onclick={()=>apply(i,null)}>Undo</button>
            {/if}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  {#if error}<p role="alert">{error}</p>{/if}
  <div class="actions"><span>Enter applies one value · Esc cancels a draft</span>
    <button disabled={busy} onclick={requestClose}>Close</button>
  </div>
</dialog>
<style>
  dialog[open]{display:flex;flex-direction:column;max-width:96vw;max-height:94vh;min-width:min(40em,96vw);padding:var(--space-4);overflow:hidden}
  header{display:flex;justify-content:space-between;align-items:center;gap:var(--space-4);margin-bottom:var(--space-2)}
  h2{flex:none}
  span{color:var(--dim);overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .list{min-width:0;min-height:0;overflow:auto}
  table{width:100%;border-spacing:0}
  th,td{background:var(--panel);border-bottom:1px solid var(--line)}
  th:first-child{text-align:left}
  th,button{font-family:var(--ui)}
  td,input{font:1em var(--mono);font-variant-numeric:tabular-nums;user-select:text}
  button{min-height:var(--control-sm)}
  input{position:static;text-align:right;width:10em;height:max(2em,var(--control-sm));border:1px solid var(--input-line);background:var(--bg)}
  input:focus-visible{outline:2px solid var(--focus);outline-offset:-2px}
  input.dirty{border-left:3px solid var(--warn)}
  th button{color:var(--link);background:none;border:0;text-align:left;white-space:normal}
  p{color:var(--warn)}
  .actions span{margin-right:auto}
</style>
