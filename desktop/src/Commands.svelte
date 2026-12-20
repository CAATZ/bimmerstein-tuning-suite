<script lang="ts">
  import { tick } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { editSummary, type EditReport, type View, type Area, type Operation } from "./document";
  import Guide from "./Guide.svelte";
  import Shortcuts from "./Shortcuts.svelte";
  import { commands, matches, type Command, type Choice, type Settings } from "./commands";
  import { layoutLabel, layoutNames,type Layout } from "./layout";
  import { type Palette, paletteNames, paletteLabel, palettes } from "./theme";

  type Panel = "Commands" | "Edit" | "Open" | "Keyboard Shortcuts" | "User Manual" | "About" | "Appearance";
  let {showUpdates,canEdit,grid,mode,loadRom,transform,selection,raw,appearance,compact,fontSize,palette,uiSize,
    layout,showDetails,level,colors,saveAppearance,menu,arrange,chart}:Settings & {
    showUpdates:()=>void;canEdit:boolean; grid:View; mode:string; selection:Area|null; raw:boolean; chart:boolean;
    saveAppearance:(next:Settings)=>Promise<void>;menu:()=>Record<string,Choice[]>;arrange:(name:Layout)=>void;
    loadRom:(id:string,frame:string,ref:boolean)=>void; transform:(op:Operation,amount:number|string,end?:number)=>Promise<string|undefined>;
  }=$props();
  let workspace=$state<Layout>("Automatic"),paint=$state(true),inspect=$state(true),userLevel=$state(5);
  let theme=$state("");
  let dense=$state(false), ramp=$state<Palette>("Classic Rainbow"), textSize=$state(100);
  let points=$state(11);
  let saving=$state(false), saveError=$state("");
  let panel=$state<Panel>("Commands");
  let filter=$state("");
  let modal:HTMLDialogElement;
  let reference=$state(false);
  let xmlid=$state("");
  let frame=$state("");
  let operation=$state<Operation>("add");
  let amount=$state("1"), end=$state("100");
  const two=$derived(["clamp","normalize","rampx","rampy"].includes(operation));
  const strength=$derived(operation==="smooth" || operation==="blend");
  const useAmount=$derived(!["interpolate","horizontal","vertical","row","column"].includes(operation));
  const divideZero=$derived(operation==="divide" && !!amount.trim() && Number(amount)===0);
  const numeric=$derived(!divideZero && (!useAmount || (amount.trim()!=="" && (operation==="set" || Number.isFinite(Number(amount)))
    && (!two || end.trim()!=="" && Number.isFinite(Number(end))))));
  type Calculation={report:EditReport;values:[number,number,number][]};
  let calculation=$state.raw<Calculation>();
  let request=0;
  function resetMath(){request++;calculation=undefined;saveError="";}
  async function preview(){
    if(!selection || !numeric)return;
    resetMath();
    const ticket=request;
    const {id,revision,table}=grid;
    try {
      const value=await invoke<Calculation>("preview_math",{id,revision,table,edit:{
        operation,selection,raw,amount:useAmount && operation!=="set"?Number(amount):0,end:two?Number(end):0,
        text:operation==="set"?amount:undefined
      }});
      if(ticket!==request)return;
      calculation=value;
      await tick();
      if(ticket===request && modal.open){
        const table=modal.querySelector("table");
        table?.scrollIntoView({block:"start"});
      }
    }catch(e){if(ticket===request)saveError=String(e);}
  }
  const math=[
    ["add","Add"],["subtract","Subtract"],["multiply","Multiply"],["divide","Divide"],["percent","Change by %"],["set","Set to"],
    ["interpolate","Interpolate between corners"],["horizontal","Interpolate each row"],["vertical","Interpolate each column"],
    ["rampx","Linear ramp across"],["rampy","Linear ramp down"],["row","Copy first row down"],["column","Copy first column across"],
    ["clamp","Clamp to range"],["normalize","Normalize to range"],["smooth","Smooth selection"],["blend","Blend edges"]
  ] as const;
  const rectangle=new Set<string>(["interpolate","horizontal","vertical","rampx","rampy","row","column"]);
  function setOperation(op:Operation){
    operation=op;
    resetMath();
    if(op==="smooth" || op==="blend")amount="50";
  }
  let available=$state.raw<Command[]>([]);
  const choices=$derived(matches(available,filter));
  function move(event:KeyboardEvent){
    if(!["ArrowDown","ArrowUp"].includes(event.key))return;
    event.preventDefault();
    const items=[...modal.querySelectorAll<HTMLElement>("input,button.item:enabled")];
    const index=items.indexOf(event.currentTarget as HTMLElement);
    items[(items.length+index+(event.key==="ArrowDown"?1:-1))%items.length]?.focus();
  }
  export async function show(next:Panel) {
    panel=next; filter=""; resetMath();
    if(next==="Commands"){
      available=[
        ...commands(menu()),
        ...layoutNames.filter(name=>!["Studio","Focus","Cascade"].includes(name)).map(name=>({
          name:"Layout · "+name,run:()=>arrange(name),disabled:name==="Table + graph"&&!["2D","3D"].includes(mode)
        })),
        ...math.map(([op,label])=>({name:"Math · "+label,run:()=>{setOperation(op);void show("Edit");},
          disabled:!canEdit||!selection||!!selection.cells&&rectangle.has(op)}))
      ];
    }
    if(next==="Edit"&&selection?.cells&&rectangle.has(operation))setOperation("add");
    if(next==="Appearance"){
      workspace=layout;inspect=showDetails;userLevel=level;paint=colors;
      theme=appearance; dense=compact; points=fontSize; ramp=palette; textSize=uiSize;
    }
    await tick();
    modal.showModal();
    const section=modal.querySelector("section");
    if(section)section.scrollTop=0;
    modal.querySelector<HTMLElement>("input:enabled,select:enabled,button:enabled")?.focus();
  }
  function choose(action:()=>void){modal.close(); action();}
  async function submit(){
    if(panel==="Open") choose(()=>loadRom(xmlid,frame,reference));
    else if(panel==="Appearance"){
      if(saving)return;
      saving=true;
      try{
        await saveAppearance({appearance:theme,compact:dense,fontSize:points,palette:ramp,uiSize:textSize,
          layout:workspace,showDetails:inspect,colors:paint,level:userLevel});
        modal.close();
      }catch(e){saveError=String(e);}
      finally{saving=false;}
    }
    else if(panel==="Edit"){
      if(!numeric || saving)return;
      saving=true;
      try {
        saveError=await transform(operation,!useAmount?0:operation==="set"?amount:Number(amount),two?Number(end):undefined)??"";
        if(!saveError)modal.close();
      } finally {saving=false;}
    }
    else if(panel==="Commands") {
      const first=choices[0];
      if(first&&!first.disabled)choose(first.run);
    } else modal.close();
  }
</script>
<dialog bind:this={modal} aria-label={panel==="Appearance"?"Settings":panel} oncancel={e=>{if(saving)e.preventDefault();}}>
  <form class:wide={panel==="User Manual" || panel==="Keyboard Shortcuts"} class:manual={panel==="User Manual"} onsubmit={e=>{e.preventDefault();submit();}}>
    <h2>{panel==="Appearance"?"Settings":panel}</h2>
    <section>
    {#if panel==="Commands"}
      <div class="find">
        <input aria-label="Find a command" placeholder="Find a command or shortcut…" bind:value={filter} onkeydown={move}/>
      </div>
      {#each choices as choice}
        <button type="button" class="item" title={choice.hint} onkeydown={move} aria-pressed={choice.checked} disabled={choice.disabled} onclick={()=>choose(choice.run)}>
          <span>{choice.name}</span><small>{choice.key??""}</small>
        </button>
      {:else}<p role="status">No matching commands. Try a command name or shortcut.</p>{/each}
      <button type="submit" hidden>Run</button>
    {:else if panel==="Edit"}
      {#if selection}
        <p>{grid.table} · {selection.cells?selection.cells.length+" selected":(selection.bottom-selection.top+1)+" × "+(selection.right-selection.left+1)} · {raw?"Raw":grid.unit}</p>
      {/if}
      <label>Operation
        <select value={operation} onchange={e=>setOperation(e.currentTarget.value as Operation)}>
          {#each math as [op,label]}
            <option value={op} disabled={!!selection?.cells && rectangle.has(op)}>{label}</option>
          {/each}
        </select>
      </label>
      {#if useAmount}
        <label>{strength?"Strength (%)":two?operation.startsWith("ramp")?"Start":"Minimum":"Amount"}<input required inputmode="decimal" oninput={resetMath} bind:value={amount}/></label>
        {#if two}<label>{operation.startsWith("ramp")?"End":"Maximum"}<input required inputmode="decimal" oninput={resetMath} bind:value={end}/></label>{/if}
        {#if strength}<p>{operation==="blend"?"Move edge cells toward their unselected neighbors.":"Move each selected cell toward the mean of its adjacent cells."} Use 0–100%.</p>{/if}
      {:else if !["row","column"].includes(operation)}<p>Use the selected endpoints and the table’s breakpoints.</p>{/if}
      {#if !numeric}<p role="alert">{divideZero?"Cannot divide by zero.":"Enter a number in each field."}</p>{/if}
      {#if calculation}
        <table aria-label="Math preview"><thead><tr><th>Row · column</th><th>Current</th><th>Stored result</th></tr></thead>
          <tbody>{#each calculation.values.slice(0,100) as [i,before,after]}
            <tr class:modified={before!==after}><td>{Math.floor(i/grid.x.length)+1} · {i%grid.x.length+1}</td><td>{before}</td><td>{after}</td></tr>
          {/each}</tbody></table>
        {#if calculation.values.length>100}<p>First 100 of {calculation.values.length} selected values. Counts include the full selection.</p>{/if}
      {/if}
    {:else if panel==="Open"}
      <p>Choose a definition, then its BIN.</p>
      <label>XML ID<input bind:value={xmlid} placeholder="Automatic"/></label>
      <label>Frame size in bytes<input bind:value={frame} pattern="[1-9][0-9]*" placeholder="Automatic"/></label>
      <label class="check"><input type="checkbox" bind:checked={reference}/> Select a matching full reference for MS43</label>
    {:else if panel==="Appearance"}
      <fieldset disabled={saving}><legend>Appearance</legend><div class="settings">
        <label>Theme<select bind:value={theme}><option>Dark</option><option>Light</option><option>System</option><option>High contrast</option></select></label>
        <label>Interface text<select bind:value={textSize}>
          {#each [85,90,100,110,125,140,150] as size}<option value={size}>{size}%</option>{/each}
        </select></label>
        <label>Heatmap<select bind:value={ramp}>{#each paletteNames as name}<option value={name}>{paletteLabel(name)}</option>{/each}</select></label>
        <span class="swatch" style:background={"linear-gradient(to right,"+palettes[ramp].join(",")+")"}></span>
        <label title="Editor windows fit the resulting table automatically.">Table Density<select bind:value={dense}><option value={false}>Normal</option><option value={true}>Compact</option></select></label>
        <label title="Numeric text size in points, independent of row spacing.">Base Value Font Size<input type="number" required min="7" max="24" step="1" bind:value={points}/></label>
      </div></fieldset>
      <button type="button" disabled={saving} onclick={showUpdates}>Software updates…</button>
      <fieldset disabled={saving}><legend>Workspace</legend>
        <div class="settings">
          <label>Window layout<select bind:value={workspace}>
            {#each layoutNames.filter(name=>name!=="Focus") as name}<option value={name}>{layoutLabel(name)}</option>{/each}
          </select></label>
          <label>Parameter level<select bind:value={userLevel}>
            {#each [1,2,3,4,5] as value}<option {value}>{value}</option>{/each}
          </select></label>
        </div>
        <div class="checks">
          <label class="check"><input type="checkbox" bind:checked={paint}/>Color table values</label>
          <label class="check"><input type="checkbox" bind:checked={inspect}/>Show cell inspector</label>
        </div>
      </fieldset>
    {:else if panel==="User Manual"}
      <Guide/>
    {:else if panel==="About"}
      <h3>BimmerStein Tuning Suite</h3>
      <p>0.2.0 Beta 2 · Rust Preview</p>
      <p>© 2026 CAATZ and contributors · GPL-3.0-or-later</p>
      <p>Calibration file editing, read-only logging and analysis. Hardware timing and adapter compatibility are unverified.</p>
      <p>Keep a backup of each original ROM and verify saved files independently.</p>
    {:else}
      <Shortcuts {mode} table={grid?.table} locked={grid?.tables[grid.active].locked} {chart}/>
    {/if}
    </section>
    {#if panel==="Edit" && calculation}
      <p role="status" class="summary" class:limited={calculation.report.limited>0}>{editSummary(calculation.report)}</p>
    {/if}
    {#if saveError}<p role="alert">{saveError}</p>{/if}
    <div class="actions">
      {#if panel==="Keyboard Shortcuts"}<button type="button" onclick={()=>show("User Manual")}>User Manual</button>{/if}
      {#if panel==="Appearance"}<button class="reset" type="button" disabled={saving} onclick={()=>{
        theme="Dark";dense=false;points=11;ramp="Classic Rainbow";textSize=100;
      }}>Reset appearance</button><button class="primary" type="submit" disabled={saving}>OK</button>{/if}
      {#if panel==="Edit"}
        <!-- Enter in an operand activates the first submit button. Explicit Apply remains available. -->
        <button class:primary={!calculation} type={calculation?"button":"submit"} disabled={!numeric || saving}
          onclick={e=>{e.preventDefault();void preview();}}>Preview</button>
      {/if}
      {#if panel==="Edit" || panel==="Open"}<button class:primary={panel==="Open" || !!calculation} type="submit" disabled={panel==="Edit" && (saving||!numeric)}>{panel==="Open"?"Choose files…":"Apply"}</button>{/if}
      <button type="button" disabled={saving} onclick={()=>modal.close()}>{["Open","Edit","Appearance"].includes(panel)?"Cancel":"Close"}</button>
    </div>
  </form>
</dialog>
<style>
  dialog {padding:0;overflow:hidden}
  form {display:flex;flex-direction:column;width:min(32em,92vw - 2px);max-height:calc(90dvh - 2px)}
  .wide {width:min(52em,92vw - 2px);line-height:1.45;overflow-wrap:anywhere}
  .manual section {display:flex;flex-direction:column;overflow:hidden}
  .find {position:sticky;top:0;background:var(--panel);padding:var(--space-2) 0;z-index:1}
  .find input[aria-label]{margin:0}
  .checks label{margin:var(--space-1) 0}
  .checks{display:flex;justify-content:flex-start;gap:var(--space-1) var(--space-4);flex-wrap:wrap}
  section {overflow:auto;min-height:0;padding:0 var(--space-4);scrollbar-width:thin}
  .summary {margin:0;flex:none;padding:var(--space-2) var(--space-4) 0;background:var(--bar);font-variant-numeric:tabular-nums}
  .summary.limited {color:var(--warn);font-weight:600}
  h2 {font-weight:600;color:inherit;padding:var(--space-2) var(--space-4)}
  [role=alert] {flex:none;margin:var(--space-1) var(--space-3) 0;color:var(--focus);max-height:4em;overflow:auto}
  fieldset {margin:var(--space-4) 0 0;border:0;min-width:0;padding:var(--space-2) 0}
  legend {font-weight:600;padding:0;color:var(--text)}
  table{width:100%;text-align:right;font-variant-numeric:tabular-nums;border-collapse:collapse}
  table :is(td,th){padding:var(--space-1) var(--space-2);border-bottom:1px solid var(--line)}
  td{user-select:text}
  th{position:sticky;top:0;background:var(--bar)}
  tr.modified td:last-child{color:var(--focus);font-weight:600}
  .actions {margin:0;padding:var(--space-3) var(--space-4);background:var(--bar)}
  .actions button {min-width:5em}
  .actions .reset {margin-right:auto;border-color:transparent;background:transparent;color:var(--dim)}
  .actions .reset:hover {background:var(--hover);color:var(--text)}
  .settings {display:grid;grid-template-columns:11em minmax(0,1fr);gap:var(--space-2) var(--space-3);margin:var(--space-1) 0}
  .swatch{height:.6em;grid-column:-2/-1;border-radius:3px;margin-bottom:var(--space-2)}
  .settings label {display:grid;grid-column:1/-1;grid-template-columns:subgrid;align-items:center;margin:0}
  .settings input:not([type=checkbox]),.settings select {min-width:0;min-height:var(--control-md);margin:0}
  @media(max-width:24rem){.settings {grid-template-columns:1fr;gap:var(--space-1)}}
  @media(max-height:25rem){
    fieldset {margin:var(--space-1) 0 0}
    .settings {gap:var(--space-1) var(--space-2);margin:0}
    .settings input:not([type=checkbox]),.settings select {margin:0;height:2.1em}
  }
  input {font:inherit; color:inherit; background:var(--control); border:1px solid var(--line); padding:var(--space-1) var(--space-2); border-radius:var(--radius)}
  input:not([type=checkbox]),select {display:block; width:100%; margin:var(--space-1) 0}
  input[aria-label] {margin:var(--space-2) 0}
  .item {scroll-margin:3.5em 0;gap:var(--space-2);min-height:var(--control-md);overflow-wrap:anywhere;width:100%; display:flex; justify-content:space-between; text-align:left; border:0; background:transparent; padding:var(--space-1) var(--space-2)}
  .check {display:flex;align-items:center;gap:var(--space-2);min-height:var(--control-sm)}
  small {color:var(--dim);white-space:nowrap}
  .item:hover:enabled,.item:focus-visible{background:var(--control)}
  [hidden]{display:none}
</style>
