<script lang="ts">
  let {mode,table,locked,chart,logger}:{
    mode?:string;table?:string;locked?:boolean;chart?:boolean;logger?:string;
  }=$props();
  const loggerTips:Record<string,string>={
    Data:"Select Poll to capture a channel. Data shows readings in Diagnostics, Review adds a trace and Gauges adds an instrument. Use Reset min/max to start a new comparison.",
    Graph:"Drag with Shift or use A / B to select a time interval. Analyze selection uses the original readings. Full recording reaches samples outside the recent display.",
    Dashboard:"Choose a layout or open an instrument menu to change style, size or warning. Drag a handle to reorder.",
    Dyno:"Start capture uses incoming P8 and P13 for power, or P9 for elapsed time. Play a paused replay to feed it. Stop capture calculates the run. Cancel capture keeps the previous result. You can also load a CSV or select an interval in Review.",
    AFR:"Select measured and target channels with AFR units. Each pair must come from the same sample.",
    MAF:"Pause and verify channel assignments. Check filter coverage and extrapolation before reviewing the MAF scaling table in the editor.",
    Injector:"Pause and check fuel density, stoichiometric AFR, load and pulse width. Select a compatible flow or latency table before review."
  };
  const keys=[
    ["Ctrl+P · Ctrl+K","Find a command or go to a table"],
    ["Alt+F / E / C / L / V / W / H","Open a menu. Use arrows, Enter and Esc to navigate."],
    ["Ctrl+O · Ctrl+W · F5","Open, close or reload the selected ROM"],
    ["Ctrl+S · Ctrl+Shift+S","Save the selected ROM or Save As"],
    ["F2 · Enter · Esc","Edit, commit or cancel a value"],
    ["Shift+arrows · Ctrl+click","Select a rectangle or individual cells"],
    ["Page Up / Page Down","Increase or decrease by a fine step. Hold Shift for coarse steps. In Studio, select cells first."],
    ["+ / _","Increase or decrease by a coarse step. Use − to start a negative value."],
    ["Ctrl+C · Ctrl+Shift+C · Ctrl+V","Copy selection, copy the whole table including breakpoints, or paste"],
    ["Ctrl+Z · Ctrl+Y","Undo or redo in this table or Studio layer"],
    ["Ctrl+Shift+Z","Revert the editor table and clear its history"],
    ["Shift+I · Ctrl+Shift+M","Interpolate a rectangle or open Map Studio"],
    ["Ctrl++ / − / 0","Zoom in, zoom out or reset the grid"],
    ["Ctrl+Tab · Ctrl+Shift+Tab","Next or previous window"],
    ["Ctrl+Alt+1 / 2 / 3","Freeform, Pair windows or Focus"],
    ["Ctrl+F4 · Ctrl+L","Close active window or open Logger"]
  ];
  const loggerKeys=[
    ["F1","Start or stop recording"],
    ["F9","Clear the channel selection when logging is stopped"],
    ["F11","Show or hide the channel list"],
    ["F12","Cycle instrument styles"],
    ["Home","Reset graph range while the plot has focus"]
  ];
</script>

{#if logger}
  <p>{loggerTips[logger]}</p>
  <p>Play advances a demo, CSV or diagnostic replay. Pause and Resume control adapter polling. F1 records new samples to CSV.</p>
  <p>Recent history holds up to 200 samples. Open the saved CSV in Review for earlier readings.</p>
{:else}
  <p><strong>{table??"Workspace"}</strong> ·
    {#if locked}This parameter is read-only. The inspector shows its storage, limits and source.
    {:else if chart}Use a standard view to check corners. Enable graphical editing to change a point. Esc cancels a drag.
    {:else if mode==="Switch"}Choose a state or toggle a named bit. Check the complete stored word and changed bits.
    {:else if mode==="Scalar"}Use Fine or Coarse in the table toolbar. The inspector shows the requested steps and storage resolution.
    {:else if table}Select cells and open Edit selection to preview the stored result before applying a change.
    {:else}Open a ROM, choose a parameter, then use Window to arrange the workspace.
    {/if}
  </p>
{/if}
<dl>
  {#each logger?loggerKeys:keys as [key,description]}
    <dt>{key}</dt><dd>{description}</dd>
  {/each}
</dl>
<style>
  p{line-height:1.4;overflow-wrap:anywhere}
  dl{display:grid;grid-template-columns:minmax(0,auto) 1fr;gap:var(--space-2) var(--space-4);margin:var(--space-4) 0}
  dt{font:.94em var(--mono);color:var(--chart);overflow-wrap:anywhere}
  dd{margin:0}
  @media(max-width:34rem){dl{grid-template-columns:1fr;gap:var(--space-1)}dd{margin-bottom:var(--space-2)}}
</style>
