<script lang="ts">
  import {onMount,tick} from "svelte";
  import {invoke} from "@tauri-apps/api/core";

  type State={
    phase:"disabled"|"idle"|"checking"|"current"|"available"|"downloading"|"verifying"|"ready"|"error"|"cancelled";
    current:string;version:string|null;platform:string;installed:boolean;
    filename:string|null;notes:string;size:number;received:number;error:string|null;
  };
  type Prefs={automatic:boolean;download:boolean;checked:number;attempted:number;target:string};
  let {idle,install,notice}:{
    idle:boolean;install:()=>Promise<void>;notice:(available:boolean)=>void;
  }=$props();
  let dialog:HTMLDialogElement;
  let statusView=$state.raw<State>(),prefs=$state.raw<Prefs>();
  let error=$state(""),hold=$state(""),pending=$state(false),confirming=$state(false);
  let nested=$state(false);
  const operating=$derived(!!statusView && ["checking","downloading","verifying"].includes(statusView.phase));
  const target=$derived(statusView?[statusView.platform,statusView.installed,statusView.current].join("/"):"");
  const available=$derived(!!statusView?.version);
  const compatible=$derived(prefs?.target===target);
  const last=$derived(compatible&&prefs?.checked?new Date(prefs.checked).toLocaleString():"Never");
  const mb=(bytes:number)=>(bytes/1e6).toFixed(1)+" MB";
  let disposed=false;
  let timer:number|undefined;
  let checking=false,autoDownload=false;
  function schedule(ms:number){
    clearTimeout(timer);
    if(!disposed)timer=window.setTimeout(()=>void refresh(),ms);
  }
  async function persist(change:Partial<Prefs>){
    prefs=await invoke<Prefs>("update_preferences",{prefs:{...prefs,...change}});
  }
  async function stamp(change:Partial<Prefs>){
    // A read-only profile can still check, but should not retry every poll.
    try{await persist(change);}
    catch(e){
      prefs={...prefs!,...change};
      error="Update history was saved for this session only. "+String(e);
    }
  }
  async function option(change:Partial<Prefs>){
    if(pending)return;
    pending=true;
    error="";
    try{
      await persist(change);
      autoDownload=!!(prefs?.automatic && prefs.download && statusView?.phase==="available");
    }
    catch(e){error=String(e);}
    finally{pending=false;schedule(250);}
  }
  async function reason(){
    if(nested)return "Close Settings, then choose Software updates from Help to install.";
    try{await invoke("update_idle");return "";}
    catch(e){return String(e);}
  }
  async function start(command:string){
    if(command==="check_updates"){
      checking=true;
      autoDownload=false;
      await stamp({target,attempted:Date.now(),checked:compatible?prefs!.checked:0});
    }
    await invoke(command);
    statusView=await invoke<State>("update_status");
  }
  async function act(command:string){
    if(pending)return;
    pending=true;error="";confirming=false;
    try{await start(command);}
    catch(e){checking=false;error=String(e);}
    finally{pending=false;schedule(80);}
  }
  async function refresh(){
    if(pending){schedule(300);return;}
    pending=true;
    try{
      const first=!statusView;
      prefs??=await invoke<Prefs>("update_preferences");
      statusView=await invoke<State>("update_status");
      notice(!!statusView.version);
      if(first && compatible && prefs.automatic && prefs.download && statusView.phase==="available")autoDownload=true;
      if(checking&&!operating){
        checking=false;
        if(!statusView.error && ["available","ready","current"].includes(statusView.phase)){
          await stamp({target,checked:Date.now()});
          autoDownload=statusView.phase==="available"&&prefs.automatic&&prefs.download;
        }
      }
      if(dialog.open && statusView.phase==="ready" && statusView.installed)hold=await reason();
      if(operating || !prefs.automatic || !idle || confirming || statusView.phase==="disabled")return;
      const otherDialog=()=>[...document.querySelectorAll("dialog[open]")].some(d=>d!==dialog);
      if(otherDialog())return;
      const age=Date.now()-prefs.attempted;
      const due=!compatible || age>=86400000 || age<0;
      if((due||autoDownload) && !await reason() && !confirming && idle && !otherDialog()){
        if(due)await start("check_updates");
        else {
          autoDownload=false;
          if(prefs.download && statusView.phase==="available")await start("download_update");
        }
      }
    }catch(e){checking=false;error=String(e);}
    finally{
      pending=false;
      if(operating || checking || dialog?.open || (prefs?.automatic && statusView?.phase!=="disabled")){
        schedule(operating||checking?300:dialog?.open?1800:30000);
      }
    }
  }
  onMount(()=>{
    schedule(350);
    return ()=>{disposed=true;clearTimeout(timer);};
  });
  export function open(settings=false){
    nested=settings;confirming=false;hold="";
    if(!dialog.open)dialog.showModal();
    schedule(20);
  }
  async function confirm(){
    if(!confirming){confirming=true;return;}
    hold=await reason();
    if(hold || !dialog.open || !confirming || statusView?.phase!=="ready")return;
    dialog.close();
    await tick();
    await install();
  }
</script>

<dialog bind:this={dialog} aria-label="Software updates" onclose={()=>{confirming=false;nested=false;}}>
  <h2>Software updates</h2>
  <div class="body">
    {#if statusView && prefs}
      <div class="versions">
        <div>Current version <b>{statusView.current}</b></div>
        {#if statusView.version}<div class="available">Available <b>{statusView.version}</b></div>{/if}
      </div>
      <p class="muted">{statusView.platform} · {statusView.installed?"Setup":"Portable"} · Last checked {last}</p>
      <div class="options">
        <label><input type="checkbox" checked={prefs.automatic} disabled={pending}
          onchange={e=>void option({automatic:e.currentTarget.checked})}/> Check for updates automatically</label>
        <p class="muted">Once a day while idle, including at startup if due.</p>
        <label><input type="checkbox" checked={prefs.download&&prefs.automatic} disabled={pending||!prefs.automatic}
          onchange={e=>void option({download:e.currentTarget.checked})}/> Download updates automatically</label>
        <p class="muted">Installation always asks first.</p>
      </div>
      <div role="status">
        {#if statusView.phase==="disabled"}This build has no configured update feed. Check the release page manually.
        {:else if statusView.phase==="checking"}Checking for updates…
        {:else if statusView.phase==="current"}Up to date.
        {:else if statusView.phase==="cancelled"}Cancelled. You can try again.
        {:else if statusView.phase==="verifying"}Verifying download…
        {:else if statusView.phase==="downloading"}
          Downloading · {mb(statusView.received)} of {mb(statusView.size)}
          <progress max={statusView.size} value={statusView.received} aria-label="Download progress"></progress>
        {:else if statusView.phase==="ready"}
          Verified · {statusView.filename}
          {#if !statusView.installed}<p>Extract into a new folder. Keep your existing files and backups.</p>{/if}
        {:else if statusView.phase==="available"}Update available · {mb(statusView.size)}
        {:else if statusView.phase==="idle"}Ready to check for updates.{/if}
      </div>
      {#if available && statusView.notes}<h3>What’s new</h3><p class="notes copyable">{statusView.notes}</p>{/if}
      {#if statusView.error}<p class="problem" role="alert">{statusView.error}</p>{/if}
      {#if statusView.phase==="ready" && statusView.installed}
        {#if hold}<p class="problem">{hold}</p>
        {:else if confirming}<p class="problem">Close the editor and Logger and start Setup? Export temporary recordings first. If a ROM has unsaved changes, you’ll be asked to save it first.</p>{/if}
      {/if}
    {:else if !error}<p>Reading update settings…</p>{/if}
    {#if error}<p class="problem" role="alert">{error}</p>{/if}
  </div>
  <div class="actions">
    {#if statusView && !operating}
      {#if statusView.phase==="disabled"||statusView.phase==="error"}<button onclick={()=>act("open_releases")}>View releases</button>{/if}
      {#if statusView.phase!=="disabled" && !confirming}
        <button class:primary={!available} disabled={pending} onclick={()=>act("check_updates")}>Check for updates</button>
      {/if}
    {/if}
    <button onclick={()=>dialog.close()}>{confirming?"Cancel":"Close"}</button>
    {#if operating}
      <button disabled={pending} onclick={()=>act("cancel_update")}>{statusView?.phase==="checking"?"Cancel check":"Cancel download"}</button>
    {:else if statusView?.phase==="ready"}
      {#if statusView.installed}
        <button class="primary" disabled={!!hold||pending} onclick={confirm}>{confirming?"Close and install":"Install update…"}</button>
      {:else}<button class="primary" onclick={()=>act("show_update")}>Open download folder</button>{/if}
    {:else if available}
      <button class="primary" disabled={pending} onclick={()=>act("download_update")}>Download update</button>
    {/if}
  </div>
</dialog>
<style>
  dialog[open]{display:flex;flex-direction:column;width:min(38em,95vw);max-height:92dvh;gap:var(--space-3);overflow:auto}
  h2,h3,p{margin:0}
  h3{font-size:1em;margin-top:var(--space-2)}
  .body{display:flex;flex-direction:column;gap:var(--space-2);overflow:auto;min-height:6em;overflow-wrap:anywhere}
  .versions,.actions{display:flex;flex-wrap:wrap;gap:var(--space-2)}
  .versions>div{flex:1;min-width:12em;padding:var(--space-2);border:1px solid var(--line);border-radius:4px}
  b{display:block;font:600 1.08em var(--mono);margin-top:4px}
  .available b{color:var(--chart)}
  .muted{color:var(--dim)}
  .options{display:grid;gap:4px;padding-block:var(--space-2);border-block:1px solid var(--line)}
  .options label{margin:0;display:flex;align-items:center;gap:6px;min-height:var(--control-sm)}
  .options p{padding-left:2em;margin-bottom:4px}
  .notes{white-space:pre-wrap;user-select:text}
  .problem{color:var(--warn)}
  progress{width:100%;accent-color:var(--accent)}
  .actions{justify-content:flex-end;flex:none;margin-top:0}
</style>
