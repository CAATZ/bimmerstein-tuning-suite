<script lang="ts">
  import GridMenu from "./GridMenu.svelte";
  import { number } from "./analysis";
  import type { Operation } from "./document";

  let {adjust,adjustOperand}:{
    adjust:(operation:Operation,amount:number)=>void;
    adjustOperand:(operation:Operation,amount:number)=>Promise<string>;
  }=$props();
  let menu:ReturnType<typeof GridMenu>, trigger:HTMLButtonElement;
  let dialog:HTMLDialogElement, input:HTMLInputElement;
  let error=$state(""), pending=$state(false);
  type Command={name:string;operation:Operation;label:string;initial:number;decrease?:boolean};
  const set:Command={name:"Set value…",operation:"set",label:"Set selected cells to",initial:0};
  const multiply:Command={name:"Multiply…",operation:"multiply",label:"Multiply selected cells by",initial:1};
  const commands:Command[]=[
    {name:"Add…",operation:"add",label:"Add to selected cells",initial:0},
    {name:"Subtract…",operation:"subtract",label:"Subtract from selected cells",initial:0},
    multiply,
    {name:"Divide…",operation:"divide",label:"Divide selected cells by",initial:1},
    {name:"Increase by Percent…",operation:"percent",label:"Increase selected cells by percent",initial:1},
    {name:"Decrease by Percent…",operation:"percent",label:"Decrease selected cells by percent",initial:1,decrease:true}
  ];
  let command=$state.raw(set);

  export function multiplySelection(){ask(multiply);}
  export function setValue(){ask(set);}
  function ask(item:typeof command){
    command=item;
    error="";
    input.value=String(item.initial);
    dialog.showModal();
    input.select();
  }
  async function submit(event:SubmitEvent){
    event.preventDefault();
    if(pending)return;
    try{
      const value=number(input.value);
      if(Math.abs(value)>1e12)throw Error("Enter a value between −10¹² and 10¹².");
      if(command.operation==="divide" && value===0)throw Error("Division by zero. Enter a nonzero divisor.");
      pending=true;
      const failure=await adjustOperand(command.operation,command.decrease?-value:value);
      if(failure)throw Error(failure);
      dialog.close();
    }catch(e){
      error=(e as Error).message;
      input.focus();
      input.select();
    }finally{pending=false;}
  }
  export function adjustments(prepare:()=>void){
    return commands.map(item=>({
      name:item.name,key:item.operation==="multiply"?"*":undefined,
      run:()=>{prepare();ask(item);}
    }));
  }
  export function open(button:HTMLButtonElement){
    trigger=button;
    const box=trigger.getBoundingClientRect();
    const actions=[
      ...adjustments(()=>trigger.focus()),
      {name:"Interpolate Selection",icon:"interpolate",separator:true,run:()=>adjust("interpolate",0)}
    ];
    void menu.open(box.left,box.bottom,actions);
  }
</script>

<GridMenu bind:this={menu} label="Adjust" back={()=>trigger.focus()}/>
<dialog bind:this={dialog} aria-labelledby="adjust-title" oncancel={e=>{if(pending)e.preventDefault();}}>
  <form onsubmit={submit} aria-busy={pending}>
    <h2 id="adjust-title">Adjust selected cells</h2>
    <label>{command.label}
      <input bind:this={input} inputmode="decimal" readonly={pending} aria-invalid={!!error} oninput={()=>error=""}/>
    </label>
    {#if error}<div class="failed" role="alert">{error}</div>{/if}
    <div class="actions">
      <button type="button" disabled={pending} onclick={()=>dialog.close()}>Cancel</button>
      <button class="primary" type="submit" disabled={pending}>Adjust selection</button>
    </div>
  </form>
</dialog>

<style>
  dialog {width:25em;padding:var(--space-4)}
  h2 {color:var(--text);background:none;padding:0;font-size:1.15em;font-weight:600}
  label {margin:var(--space-3) 0}
  input {display:block;width:100%;margin-top:var(--space-1);background:var(--control);color:var(--text);
    border:1px solid var(--input-line);border-radius:var(--radius);padding:var(--space-1) var(--space-2);font:1em var(--mono);min-height:var(--control-md)}
  input[aria-invalid=true] {border-color:var(--danger)}
  .actions button {min-width:6em;min-height:var(--control-md)}
</style>
