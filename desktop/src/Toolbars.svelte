<script lang="ts">
  import {hidePanel,popoverTag,showPanel} from "./popovers";
  import {layoutLabel} from "./layout";
  import StepButtons from "./StepButtons.svelte";
  import type { Operation, View } from "./document";

  let {
    layout, returnLayout, grid, target, editable, busy, focus, compared, canPair, canEdit, short,
    raw = $bindable(), colors = $bindable(), surface, command, transform, choosePartner
  }: {
    layout:string;returnLayout:string;grid: View | undefined; target: View | undefined; editable: boolean; busy: boolean;
    focus: boolean; compared: boolean; canPair: boolean; canEdit: boolean;
    short: boolean;
    raw: boolean; colors: boolean; surface: boolean;
    command: (name: string) => void;
    choosePartner?: (button:HTMLButtonElement)=>void;
    transform: (op: Operation, amount: number|string) => void;
  } = $props();

  let kind = $derived(grid?.tables[grid.active].kind);
  let numeric = $derived(kind === "2D" || kind === "3D");
  let hasScale = $derived(!!grid && kind !== "Switch");
  const definedUnit = $derived(grid?.unit || "Defined");
  const unit = $derived(raw ? "Raw value" : definedUnit);
  let value = $state("");
  let operand = $state("");
  let zeroDivisor = $state(false);
  let mathError=$state("");
  let mathBox=$state<HTMLElement>();
  const operations = [
    ["+", "add", "Add"], ["−", "subtract", "Subtract"],
    ["×", "multiply", "Multiply"], ["÷", "divide", "Divide"],
    ["+%", "percent", "Increase by percent"], ["−%", "percent", "Decrease by percent"]
  ] as const;

  function apply(op: Operation, input: string, sign = 1) {
    if(!canEdit)return;
    mathError="";
    if(!input.trim()){mathError=op==="set"?"Enter a value.":"Enter a math operand.";return;}
    if (op==="set") {
      hidePanel(mathBox);
      transform(op,input);
      return;
    }
    if(!Number.isFinite(Number(input))){mathError="Enter a number.";return;}
    zeroDivisor = op === "divide" && Number(input) === 0;
    if(zeroDivisor)mathError="Cannot divide by zero.";
    if (!zeroDivisor) {
      hidePanel(mathBox);
      transform(op, sign * Number(input));
    }
  }
  export function multiply(){
    if(!canEdit)return;
    apply("multiply",operand);
    if(mathError && mathBox){
      showPanel(mathBox);
      mathBox.querySelector<HTMLInputElement>(".operand")?.focus();
    }
  }
</script>

{#snippet action(name: string, icon: string, title: string, disabled: boolean)}
  <button class="icon" aria-label={name === "Close" ? "Close file" : name}
    data-testid={name === "Reload" ? "reopen" : undefined}
    {title} {disabled} onclick={() => command(name)}>
    <i style:--icon={"url('/icons/" + icon + ".svg')"}></i>
  </button>
{/snippet}

<div class="row" role="toolbar" aria-label="Editor">
  {@render action("Open", "open", "Open ROM (Ctrl+O)", !editable)}
  {@render action("Save", "save", target ? "Save " + target.name + " (Ctrl+S)" : "Save (Ctrl+S)", busy || !target || target.reference || target.read_only)}
  {#if target}<strong class="save-to" title={"Ctrl+S · "+(target.path||target.name)} aria-label={"Save target "+target.name}>
    <small>{target.read_only?"Read only":target.reference?"Reference":"Save"}</small> <bdi>{target.name}</bdi><span class="dirty" class:visible={target.dirty} aria-hidden="true">●</span>
  </strong>{/if}
  {@render action("Close", "close", "Close selected file", busy || !target)}
  {@render action("Reload", "refresh", "Reload from disk (F5)", busy || !target)}
  <span></span>
  {@render action("Logger", "logger", "Logger", false)}
  {@render action("Settings", "settings", "Settings", false)}
  {@render action("MAF Transfer Functions", "maf", "MAF Transfer Functions…", !editable)}
  <span></span>
  <button class="layout" aria-label="Layouts" title={"Arrange windows · "+layoutLabel(layout)} onclick={()=>command("Layouts")}>
    <svg width="16" height="16" viewBox="0 0 18 16" stroke="currentColor" stroke-width="1.75" fill="none" aria-hidden="true">
      <rect x="1" y="1" width="9" height="14" rx="1"/><rect x="12.5" y="1" width="4.5" height="6" rx="1"/><rect x="12.5" y="9" width="4.5" height="6" rx="1"/>
    </svg><b>Layouts</b><b class="current">{layoutLabel(layout)}</b> ▾
  </button>
  <button class="quick" aria-pressed={layout==="Studio"} onclick={() => command("Studio")}
    title={layout==="Studio"?"Return to "+layoutLabel(returnLayout)+" (Ctrl+Alt+1)":"Move and resize windows freely (Ctrl+Alt+1)"}>Freeform</button>
  <button class="quick" aria-pressed={compared} disabled={!editable || !canPair} onclick={() => command("Compare")}
    title={compared ? "Unpair windows (Ctrl+Alt+2)" : canPair ? "Pair windows side by side. Matching tables in different BINs show source values or differences (Ctrl+Alt+2)" : "Open another table to pair windows"}>Pair windows</button>
  <button class="partners" aria-label="Pair with…" title="Pair with…" aria-haspopup="menu"
    disabled={!choosePartner} onclick={e=>choosePartner?.(e.currentTarget)}>▾</button>
  <button class="quick" aria-pressed={focus} title="Focus (Ctrl+Alt+3)" onclick={() => command("Focus")}>Focus</button>
</div>

{#if grid && kind!=="Switch"}
<div class="row edits" class:short role="toolbar" aria-label="Table">
  <label><span class="caption">Scale</span>
    <select aria-label="Scale" bind:value={raw} disabled={!editable || !hasScale} title={hasScale ? unit : ""}>
      <option value={false}>{short ? definedUnit.split(" [",1)[0] : definedUnit}</option>
      <option value={true}>Raw value</option>
    </select>
  </label>
  <span></span>
  <StepButtons view={grid} {raw} disabled={!canEdit} onstep={amount=>transform("increment",amount)}
    hint={grid.tables[grid.active].locked?"Read-only table":!canEdit && editable?"Select an editable value":undefined}/>
  <span></span>
  {#if short}
    <button class="math-toggle" popovertarget="table-math" aria-label="Set / Math…" title="Set value and math operations" disabled={!canEdit}>
      <i style:--icon="url('/icons/adjust.svg')"></i><span class="caption">Set / Math…</span>
    </button>
    <svelte:element this={popoverTag} popover="auto" id="table-math" bind:this={mathBox} role="group" aria-label="Selection math">
      {@render mathActions()}
    </svelte:element>
  {:else}
    {@render mathActions()}
  {/if}
  <span></span>
  {#if numeric}<button class="icon" aria-label="Heatmap" title="Heatmap colors" aria-pressed={colors} disabled={!numeric}
    onclick={() => colors = !colors}><i style:--icon="url('/icons/color.svg')"></i></button>
  <button class="icon" aria-label={kind==="3D"?"3D":"Open curve"} title={kind==="3D"?"3D surface":"Curve"} data-testid="surface-toggle" aria-pressed={surface}
    disabled={!editable} onclick={() => command("Surface")}><i style:--icon={kind==="3D"?"url('/icons/cube.svg')":"url('/icons/curve.svg')"}></i></button>
  {/if}
</div>
{:else if grid}
  <div class="row edits" role="toolbar" aria-label="Switch">
    {@render action("Undo", "undo", "Undo last change (Ctrl+Z)", !editable || !grid.can_undo)}
    {@render action("Redo", "redo", "Redo last change (Ctrl+Y)", !editable || !grid.can_redo)}
    <span></span>
    <strong>{grid.flags?grid.flags.filter(f=>f.on).length+" of "+grid.flags.length+" flags on":grid.cells[0][0].text}</strong>
    <small>{grid.tables[grid.active].locked?"Locked":grid.dirty_tables.includes(grid.active)?"Unsaved":"Matches disk"}</small>
    <button disabled={!editable || grid.tables[grid.active].locked} onclick={()=>command("Revert")} title="Restore this table to its revert point and clear table history">Revert</button>
  </div>
{/if}

{#snippet mathActions()}
  <label>
    <input aria-label="Set value" placeholder="Value" disabled={!canEdit} bind:value oninput={()=>mathError=""} inputmode="decimal"
      title={raw?"Whole number or 0x hex":grid?.cells[0]?.[0]?.text.startsWith("0x")?"Hexadecimal, with or without 0x":"Value in "+unit}
      onkeydown={e => { if (e.key === "Enter") { e.preventDefault(); apply("set", value); } }} />
  </label>
  <button disabled={!canEdit} onclick={() => apply("set", value)}>Set</button>
  <span></span>
  <label>Math
    <input class="operand" aria-label="Math operand" disabled={!canEdit} placeholder="Value" inputmode="decimal"
      bind:value={operand} oninput={() => {zeroDivisor=false;mathError="";}}
      aria-invalid={zeroDivisor || (!!operand && !Number.isFinite(Number(operand)))}
      title={zeroDivisor ? "Cannot divide by zero" : "Operand for +, −, ×, ÷, +%, and −%"} />
  </label>
  {#if mathError}<small role="alert" class="failed">{mathError}</small>{/if}
  {#each operations as [symbol, op, title]}
    <button class="math" {title} aria-keyshortcuts={op==="multiply"?"*":undefined} disabled={!canEdit}
      onclick={() => apply(op, operand, symbol === "−%" ? -1 : 1)}>{symbol}</button>
  {/each}
{/snippet}

<style>
  .save-to {display:flex;gap:var(--space-1);align-items:center;max-width:clamp(9em,18vw,24em);font-weight:600}
  .save-to .dirty {visibility:hidden}
  .save-to .dirty.visible {visibility:visible;color:var(--warn)}
  .save-to small {color:var(--dim);font-weight:400}
  .save-to bdi {overflow:hidden;text-overflow:ellipsis;direction:rtl;text-align:left}
  .row,label {display:flex;align-items:center;gap:var(--space-1);white-space:nowrap}
  .row {
    --size:max(var(--control-md),2em);
    flex:none;min-width:0;background:var(--bar);padding:var(--space-1) var(--space-3);
    overflow-x:auto;scrollbar-width:thin
  }
  .row > * {flex:none}
  .row > span {width:var(--space-2)}
  .edits {background:var(--panel)}
  @container editor (height >= 39em) and (width >= 70em) {
    .edits {padding-block:var(--space-2)}
  }
  .math-toggle i {display:none}
  #table-math:is(:popover-open,:global([open])) {
    display:flex;align-items:center;flex-wrap:wrap;gap:var(--space-2);width:min(23em,92vw);
    background:var(--panel);color:var(--text);border:1px solid var(--line);border-radius:8px;
    padding:var(--space-3);max-height:80vh;overflow:auto
  }
  #table-math>span {width:100%}
  #table-math label {flex:1 0 60%}
  #table-math input {flex:1;min-width:0}
  #table-math button {background:var(--control);border-color:var(--line);flex:1}
  button {
    padding:0 var(--space-2);font:inherit;color:var(--text);height:var(--size);
    border:1px solid transparent;background:transparent
  }
  button.icon {width:var(--size);padding:0;color:var(--dim)}
  i {width:var(--icon-md);height:var(--icon-md)}
  button.partners {padding:0;width:var(--control-sm);margin-left:calc(-1 * var(--space-1));border-left-color:var(--line);border-radius:0 4px 4px 0}
  button:enabled:hover {color:var(--text);background:var(--hover)}
  button[aria-pressed=true] {color:var(--text);border-color:var(--input-line);background:var(--control);box-shadow:inset 0 -2px var(--focus)}
  button:disabled {opacity:.55}
  .edits .math {padding:0;min-width:var(--size);background:var(--bar)}
  .edits .math:enabled:hover {background:var(--hover)}
  select,input {
    height:var(--size);padding:0 var(--space-2);font:inherit;color:inherit;
    background:var(--bg);border:1px solid var(--input-line);border-radius:var(--radius)
  }
  select:enabled:hover,input:enabled:hover {border-color:var(--dim)}
  select:disabled,input:disabled {color:var(--dim)}
  select {min-width:8em;max-width:14em;text-overflow:ellipsis}
  input {width:6.5em}
  .operand {width:5.5em}
  input[aria-invalid=true] {border-color:var(--danger)}
  @container editor (width < 96em) {
    .row {padding-inline:var(--space-2)}
    .row>span {width:var(--space-1)}
    .edits input {width:5em}
    .edits select,.edits input {padding-inline:var(--space-1)}
  }
  @container editor (width < 80em) {
    .edits>label .caption {display:none}
    .edits .math {min-width:var(--control-sm)}
  }
  @container editor (width < 70em) or (height < 39em) {
    .row {--size:max(var(--control-sm),1.8em)}
    button {padding-inline:var(--space-1)}
  }
  .short>label .caption {display:none}
  .short select {max-width:clamp(8em,14vw,11em)}
  .layout {background:var(--control);border-color:var(--line)}
  .layout b {font-weight:600;max-width:10em;overflow:hidden;text-overflow:ellipsis}
  .layout .current {display:none}
  @container editor (width < 66em) {
    .save-to {flex:0 1 auto;min-width:0;max-width:12em}
  }
  @container editor (width < 58em) {
    .row .quick,.row .partners,.layout b {display:none}
    .layout .current {display:inline}
  }
  @container editor (width < 46em) {
    .row .layout b,.row button[aria-label="MAF Transfer Functions"] {display:none}
    .save-to {flex:1;min-width:0;max-width:14em}
    .row>span {display:none}
    .math-toggle i {display:block}
    .math-toggle .caption {display:none}
    .short .math-toggle {width:var(--size);padding:0}
  }
  @container editor (width < 36em) {
    .save-to small,.row button[aria-label="Reload"],.row button[aria-label="Close file"] {display:none}
    .row .layout {margin-left:auto}
    .row {padding-inline:var(--space-1)}
    .short>label {flex:1;min-width:4em}
    .short select {width:100%;min-width:0}
  }
  @container editor (height < 30em) {
    .row {padding-block:0}
  }
</style>
