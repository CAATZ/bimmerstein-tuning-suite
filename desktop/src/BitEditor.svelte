<script lang="ts">
  import {onMount} from "svelte";
  let {name,raw,width,signed,save,close}:{
    name:string;raw:number;width:number;signed:boolean;
    save:(value:number)=>Promise<string>;close:()=>void;
  }=$props();
  let dialog:HTMLDialogElement;
  let binary=$state(""),hex=$state(""),error=$state(""),busy=$state(false);
  let closing=$state(false);
  const length=$derived(width*8);
  let value=$state(0);
  const decimal=$derived(signed && value>=2**(length-1)?value-2**length:value);

  function display(n:number){
    value=n;
    hex=n.toString(16).toUpperCase().padStart(width*2,"0");
    binary=n.toString(2).padStart(length,"0");
    error="";
  }
  export function canLeave(){
    closing=busy || !!error || decimal!==raw;
    return !closing;
  }
  onMount(()=>{
    display(raw<0?raw+2**length:raw);
    dialog.showModal();
    dialog.querySelector("input")?.select();
  });

  function input(text:string,base:2|16){
    const digits=text.trim().replace(base===2?/^0b/i:/^0x/i,"");
    const limit=base===2?length:width*2;
    if(digits.length>limit || !(base===2?/^[01]+$/:/^[0-9a-f]+$/i).test(digits)){
      error="Enter 1 to "+limit+(base===2?" binary digits.":" hexadecimal digits.");
      if(base===2)hex="";else binary="";
    }else display(parseInt(digits,base));
    // Leave the active field as typed until the user finishes editing.
    if(base===2)binary=text;else hex=text;
  }

  async function apply(e:SubmitEvent){
    e.preventDefault();
    if(error || busy)return;
    busy=true;
    error=await save(decimal);
    busy=false;
    if(!error)dialog.close();
  }
</script>

<dialog bind:this={dialog} aria-label="Bits and hex" onclose={close} oncancel={e=>{if(busy)e.preventDefault();}}>
  <form onsubmit={apply}>
    <h2>Bits and hex</h2>
    <div>{name} · {length}-bit {signed?"signed":"unsigned"}</div>
    <div class="fields">
      <label>Hexadecimal<input value={hex} disabled={busy} spellcheck="false" autocomplete="off"
        oninput={e=>input(e.currentTarget.value,16)} onblur={()=>{if(!error)display(value);}}/></label>
      <label>Binary<input value={binary} disabled={busy} spellcheck="false" autocomplete="off"
        oninput={e=>input(e.currentTarget.value,2)} onblur={()=>{if(!error)display(value);}}/></label>
    </div>
    <div class="bits">
      {#each Array(length) as _,i}
        {@const bit=length-1-i}
        {@const on=!!(value & 2**bit)}
        <button type="button" disabled={busy || !!error} aria-label={"Bit "+bit} aria-pressed={on}
          onclick={()=>display(value+(on?-1:1)*2**bit)}>
          <small>{bit}</small>{error?"–":on?1:0}
        </button>
      {/each}
    </div>
    {#if error}<div role="alert">{error}</div>
    {:else}<div>Raw decimal <strong>{raw}</strong>{#if decimal!==raw} → <strong>{decimal}</strong>{/if}</div>{/if}
    {#if closing && !busy && (error || decimal!==raw)}
      <div role="status">Apply or cancel this edit before closing the editor.</div>
    {/if}
    <div class="actions">
      <button type="button" disabled={busy} onclick={()=>dialog.close()}>Cancel</button>
      <button class="primary" disabled={!!error || busy || decimal===raw}>Apply</button>
    </div>
  </form>
</dialog>

<style>
  dialog{width:min(36em,95vw);padding:16px}
  form{display:grid;grid-template-columns:minmax(0,1fr);gap:12px}
  form>div:not(.actions){justify-content:flex-start}
  form label{margin:0}
  h2{background:none;color:var(--text);font-size:1.25em;margin:0;padding:0}
  .fields{display:flex;gap:8px;flex-wrap:wrap}
  label{flex:1 1 8em;min-width:0;color:var(--dim)}
  label+label{flex:3 1 21em}
  input{display:block;margin-top:4px;padding:6px;width:100%;font:1em var(--mono);background:var(--control);color:var(--text);border:1px solid var(--line);border-radius:4px}
  .bits{display:grid;grid-template-columns:repeat(8,minmax(0,1fr));gap:4px}
  .bits button{display:grid;justify-items:center;font:600 1.15em var(--mono);padding:4px}
  .bits small{font-size:.8em;font-weight:400;color:var(--dim)}
  .bits [aria-pressed=true]{border-color:var(--focus);background:color-mix(in srgb,var(--accent) 24%,var(--panel))}
  .actions button{min-width:7em}
  [role=alert]{color:var(--warn)}
</style>
