<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  let { connect }: {
    connect: (options: {port:string; xml:string; simulation?:string})=>void;
  } = $props();

  let dialog:HTMLDialogElement;
  let adapter = $state("com");
  let simulation = $derived(adapter === "simulation");
  let port = $state("");
  let found = $state<string[]>([]);
  let xml = $state<File>();
  let replies = $state<File>();
  let pending = $state(false);
  let error = $state("");

  export function open() {
    if (pending) return;
    error="";
    dialog.showModal();
  }

  async function discover() {
    pending = true;
    error = "";
    try {
      found = await invoke<string[]>("logger_ports", {adapter});
      if (!found.length) error = "No ports found. Enter a port or scan again.";
      else if (!found.includes(port)) port = found[0];
    } catch (e) { error = String(e); }
    finally { pending = false; }
  }

  function choose(value:string) {
    adapter = value;
    port = ""; found = []; error = "";
    replies = undefined;
    if (value === "simulation") void discover();
  }

  async function start() {
    if (!xml || !port.trim() || (simulation && !replies)) return;
    const name = port.trim().toUpperCase();
    if (!simulation && !(adapter==="com" ? /^COM[1-9]\d*$/ : /^FTDI:\d+$/).test(name)) {
      error = adapter==="com" ? "Enter a COM port, such as COM3." : "Enter a device index, such as FTDI:0.";
      return;
    }
    pending = true;
    try {
      const options = {port:name, xml:await xml.text(), simulation:simulation ? await replies!.text() : undefined};
      if (dialog.open) {
        dialog.close();
        connect(options);
      }
    } catch (e) { error = String(e); }
    finally { pending = false; }
  }
</script>

<dialog bind:this={dialog} aria-labelledby="ds2-connection">
  <form onsubmit={event=>{event.preventDefault();void start();}}>
    <strong id="ds2-connection">Connect to DS2 logger</strong>
    <label>Adapter
      <select value={adapter} disabled={pending} onchange={e=>choose(e.currentTarget.value)}>
        <option value="com">COM serial</option><option value="ftdi">FTDI D2XX</option>
        <option value="simulation">Simulation</option>
      </select>
    </label>
    <div class="port">
      <label>Port
        <input list="ports" bind:value={port} disabled={pending || simulation}
          placeholder={adapter==="com" ? "COM3" : "FTDI:0"}/>
        <datalist id="ports">{#each found as name}<option value={name}></option>{/each}</datalist>
      </label>
      <button type="button" disabled={pending} onclick={discover}>Scan</button>
    </div>
    <label>Logger XML
      <input type="file" accept=".xml" disabled={pending} onchange={e=>xml=e.currentTarget.files?.[0]}/>
    </label>
    {#if simulation}
      <label>Replies JSON
        <input type="file" accept=".json" disabled={pending} onchange={e=>replies=e.currentTarget.files?.[0]}/>
      </label>
    {/if}
    <small>{simulation ? "Uses scripted replies. No adapter is opened." : "Read-only logging · 9600 baud · 8E2"}</small>
    {#if error}<p role="alert" class="failed">{error}</p>{/if}
    <div class="actions">
      <button type="button" onclick={()=>dialog.close()}>Cancel</button>
      <button class="primary" disabled={pending || !port.trim() || !xml || (simulation && !replies)}>Connect</button>
    </div>
  </form>
</dialog>

<style>
  button,select,input { min-height:var(--control-sm); padding:var(--space-1) var(--space-2) }
  dialog { width:32em }
  label { display:grid; grid-template-columns:7.5em minmax(0,1fr); gap:var(--space-2); align-items:center; margin:var(--space-3) 0 }
  input,select { font:inherit; min-width:0; color:var(--text); background:var(--bg); border:1px solid var(--input-line); border-radius:var(--radius) }
  .port { display:flex; align-items:center; gap:var(--space-2) }
  .port label { flex:1; min-width:0; margin:0 }
  @media(max-width:26rem){ label{grid-template-columns:minmax(0,1fr)} .port{align-items:flex-end} }
  small { color:var(--dim) }
</style>
