<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { hex, type View } from "./document";
  import PreviewCopy from "./PreviewCopy.svelte";

  type Report = {
    tables?: { equal:string[],different:string[],missing:string[],right_only:string[],pairs:Record<string,[number,number,string]> };
    sizes: [number,number];
    different: number;
    first: number | null;
    last: number | null;
    blocks: number;
  };
  let { docs,onClose,openPair }: { docs:View[],onClose:()=>void;openPair:(left:number,i:number,right:number,j:number)=>void }=$props();
  let dialog: HTMLDialogElement;
  let left = $state(0);
  let right = $state(1);
  let report = $state.raw<Report>();
  let busy = $state(false);
  let error = $state("");

  type ByteRow=[number,number|null,number|null];
  type DiskReport=Report & {token:number;paths:[string,string];same:boolean;rows:ByteRow[]};
  let disk=$state.raw<DiskReport>(), reversed=$state(false), pickerError=$state("");
  const canPair=$derived(docs.length>=2);
  let filter=$state(""), group=$state("Parameters"), page=$state(0);
  let bytes=$state.raw<ByteRow[]>([]), offsets=$state([0]);
  let copyMenu=$state<ReturnType<typeof PreviewCopy>>();
  let cursor=$state(0);
  const byte=(v:number|null)=>v==null?"—":hex(v,2);
  const byteRows=$derived(bytes.map(([address,a,b])=>[hex(address),byte(reversed?b:a),byte(reversed?a:b)]));
  const byteRow=(i:number)=>byteRows[i].join("\t");
  let directory:HTMLElement;
  const params=$derived(canPair?{id:left,revision:docs[left].revision,source:right,sourceRevision:docs[right].revision}:undefined);
  const rows=$derived.by(()=>{
    if(!report?.tables || group==="Bytes")return [];
    const {different,equal,missing,right_only,pairs}=report.tables;
    const diff=different.map(name=>({name,state:"≠",detail:pairs[name][2]}));
    const only=[...missing.map(name=>({name,state:"?",detail:"Left only"})),...right_only.map(name=>({name,state:"?",detail:"Right only"}))];
    const all=group==="Differences"?diff:group==="One side"?only:[...diff,...only,...equal.map(name=>({name,state:"=",detail:"Equal"}))];
    return all.filter(item=>item.name.toLowerCase().includes(filter.toLowerCase()));
  });
  function label(doc:View){
    const sep=doc.path.includes("\\")?"\\":"/";
    const parts=doc.path.split(sep);
    if(!doc.path||!docs.some(d=>d!==doc && d.path.split(/[\\/]/).at(-1)===parts.at(-1)))return doc.name;
    return parts.at(-2)+sep+doc.name;
  }
  function reset(){
    page=0;
    offsets=[0];
    if(directory)directory.scrollTop=0;
  }
  async function bytePage(index:number){
    error=pickerError="";
    busy=true;
    try{
      if(index>page)offsets[index]=bytes.at(-1)![0]+1;
      const start=offsets[index];
      bytes=disk?await invoke<ByteRow[]>("diff_raw_bytes",{token:disk.token,start})
        :await invoke<ByteRow[]>("diff_bytes",{...params,start});
      cursor=0;
      page=index;
      directory.scrollTop=0;
    }catch(e){error=String(e);}finally{busy=false;}
  }
  function changeGroup(name:string){
    error=pickerError="";
    group=name;
    reset();
    if(group==="Bytes")void bytePage(0);
  }
  const showBytes=$derived(group==="Bytes");
  const pages=$derived(Math.ceil((showBytes?report?.different??0:rows.length)/(showBytes?128:64)));
  function next(n:number){
    if(showBytes)void bytePage(page+n);
    else {page+=n;directory.scrollTop=0;}
  }

  function releaseDisk(){
    if(disk)void invoke("close_raw_compare",{token:disk.token});
    disk=undefined;
  }
  function clear() {
    releaseDisk();
    group="Parameters";filter="";reset();bytes=[];reversed=false;
    report = undefined;
    error = pickerError = "";
  }
  async function compare() {
    if(!params)return;
    clear();
    busy = true;
    try {
      report = await invoke("compare_images",params);
    } catch(e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
  async function compareFiles(){
    busy=true;
    pickerError="";
    try {
      // Canceling either native picker leaves the current comparison intact.
      const opened=await invoke<DiskReport|null>("open_raw_compare");
      if(!opened)return;
      reset();
      group="Bytes";
      filter=error="";
      reversed=false;
      cursor=0;
      bytes=opened.rows;
      disk=opened;
      report=opened;
    } catch(e) {
      pickerError=String(e);
    } finally {
      busy=false;
    }
  }
  onMount(()=>{
    dialog.showModal();
    if(canPair)void compare();
    return releaseDisk;
  });
</script>

{#snippet options()}
  {#each docs as doc}
    <option value={doc.id} title={doc.path||doc.name}>{label(doc)}</option>
  {/each}
{/snippet}

<dialog bind:this={dialog} class:empty={!disk && !canPair} aria-label="Compare BINs" onclose={onClose} oncancel={e=>{if(busy)e.preventDefault();}}>
  <h2>Compare BINs</h2>
  {#if disk}
    {@const a=disk.paths[reversed?1:0]}
    {@const b=disk.paths[reversed?0:1]}
    <div class="selectors">
      <bdi dir="rtl" title={a}><bdi>{a}</bdi></bdi>
      <button aria-label="Reverse files" title="Reverse files" disabled={busy} onclick={()=>reversed=!reversed}>⇄</button>
      <bdi dir="rtl" title={b}><bdi>{b}</bdi></bdi>
      {#if canPair}<button disabled={busy} onclick={compare}>Open ROMs</button>{/if}
    </div>
  {:else if canPair}
    <div class="selectors">
      <select aria-label="Left ROM" title={docs[left].path||docs[left].name} bind:value={left} disabled={busy} onchange={clear}>
        {@render options()}
      </select>
      <button aria-label="Reverse ROMs" title="Reverse ROMs" disabled={busy} onclick={()=>{[left,right]=[right,left];void compare();}}>⇄</button>
      <select aria-label="Right ROM" title={docs[right].path||docs[right].name} bind:value={right} disabled={busy} onchange={clear}>
        {@render options()}
      </select>
      <button class:primary={!report || !!error} disabled={busy} onclick={compare}>Compare</button>
    </div>
  {:else}
    <p>Compare the bytes in two files from disk. No definitions are required.</p>
  {/if}
  <div class="filter">
    {#if disk}
      <small>Disk files · Read-only snapshots</small>
    {:else if canPair}
      <select aria-label="Compare by" disabled={busy||!report} value={group} onchange={e=>changeGroup(e.currentTarget.value)}>
        {#each ["Parameters","Differences","One side","Bytes"] as category}<option>{category}</option>{/each}
      </select>
      {#if !showBytes}<input type="search" aria-label="Find comparison" placeholder="Filter parameters…" bind:value={filter} oninput={reset}/>{/if}
    {/if}
    {#if pages>1 && !error}
      <button aria-label="Previous page" disabled={busy||page===0} onclick={()=>next(-1)}>‹</button>
      <small>{page+1}/{pages}</small>
      <button aria-label="Next page" disabled={busy||page+1===pages} onclick={()=>next(1)}>›</button>
    {/if}
  </div>
  <section bind:this={directory} aria-label="Table comparison" aria-busy={busy}>
    {#if report}
      {#if showBytes && error}
        <p>Byte differences are unavailable. {disk?"Choose both files again.":"Choose Compare to try again."}</p>
      {:else if showBytes}
        <table role="grid" aria-readonly="true" aria-label="Byte differences"
          oncontextmenu={e=>copyMenu?.context(e)} onkeydown={e=>copyMenu?.keys(e)}>
          <thead><tr><th>File offset</th><th>Left</th><th>Right</th></tr></thead>
          <tbody>{#each byteRows as cells,r}
            <tr>{#each cells as value,c}
              {@const i=r*cells.length+c}
              <td tabindex={cursor===i?0:-1} onfocus={()=>cursor=i}>{value}</td>
            {/each}</tr>
            {:else}<tr><td colspan="3">{busy?"Comparing…":report.different?"No differences on this page":"Identical bytes"}</td></tr>{/each}</tbody>
        </table>
      {:else if report.tables}
        {#each rows.slice(page*64,(page+1)*64) as item}
          {@const match=report.tables.pairs[item.name]}
          <button class="parameter" disabled={busy || !match || left===right} title={left===right?"Choose two different BINs to pair tables":match?"Pair tables · "+item.name:item.detail}
             onclick={()=>{dialog.close();openPair(left,match[0],right,match[1]);}}>
            <span class:different={item.state==="≠"} class:equal={item.state==="="}>{item.state} {item.name}</span>
            <small>{item.detail}</small>
          </button>
        {:else}<p>No matching parameters</p>{/each}
      {/if}
    {/if}
  </section>
  <div class="counts" role="status">
    {#if disk?disk.same:canPair&&left===right}<strong>Same BIN selected on both sides</strong>{/if}
    {#if report}
      {#if report.tables}
        {@const {different, missing, equal, right_only} = report.tables}
        <div>{equal.length} equal, {different.length} different, {missing.length} left only, {right_only.length} right only</div>
      {/if}
      <div class="bytes">
        {disk?"":"Open ROMs including edits · "}{report.sizes[reversed?1:0]} vs {report.sizes[reversed?0:1]} bytes · {report.different} differing {report.different===1?"byte":"bytes"} across {report.blocks} contiguous {report.blocks===1?"range":"ranges"}
        {#if report.first!==null && report.last!==null}
          <div>First at {hex(report.first)} · Last at {hex(report.last)}</div>
        {/if}
      </div>
    {/if}
    {#if error||pickerError}<span role="alert" class="different">{error||pickerError}</span>
    {:else if busy}Comparing…
    {:else if !report && canPair}Choose Compare to review the selected BINs.
    {:else if !report}Choose the left file, then the right file.{/if}
  </div>
  <div class="actions">
    <button class="browse" class:primary={!canPair&&!disk} disabled={busy} title="Compare two files from disk without opening ROMs" onclick={compareFiles}>Compare files…</button>
    {#if showBytes && !busy && !error && bytes.length}
      <PreviewCopy bind:this={copyMenu} label="Byte copy commands" row={byteRow}
        whole={()=>["File offset\tLeft\tRight",...byteRows.map((_,i)=>byteRow(i))].join("\n")}/>
    {/if}
    <button disabled={busy} onclick={()=>dialog.close()}>Close</button>
  </div>
</dialog>

<style>
  dialog {width:52em;max-width:96vw;max-height:94dvh}
  dialog[open] {display:grid;grid-template-columns:minmax(0,1fr);grid-template-rows:auto auto auto minmax(2em,1fr) auto auto}
  dialog.empty[open] {width:30em;grid-template-rows:auto auto auto auto}
  .empty .filter,.empty section {display:none}
  .empty .counts {margin:0;min-height:0}
  .empty h2 {display:block}
  .selectors {display:grid;grid-template-columns:minmax(0,1fr) auto minmax(0,1fr) auto;align-items:center;gap:var(--space-2);margin:var(--space-3) 0}
  .filter,.parameter{display:flex;align-items:center;gap:var(--space-2)}
  .filter{margin-bottom:var(--space-2)}
  button,select,input{min-height:var(--control-sm)}
  .selectors button,.filter button{min-width:var(--control-sm)}
  .selectors bdi[title]{text-align:left;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;user-select:text}
  .browse{margin-right:auto}
  input{min-width:0;flex:1;padding:var(--space-1) var(--space-2);background:var(--bg);color:var(--text);border:1px solid var(--line);font:inherit}
  .parameter{width:100%;justify-content:space-between;background:none;border:0;border-radius:4px;text-align:left}
  .parameter span{white-space:normal;overflow-wrap:anywhere}
  .parameter:disabled{opacity:1}
  .parameter small{color:var(--dim);white-space:nowrap}
  table{width:100%;font:1em var(--mono);border-spacing:1px}
  select {min-width:0;text-overflow:ellipsis}
  /* Keep the filename suffix visible without moving the selector arrow. */
  option {direction:rtl;text-align:left}
  section {background:var(--bg);border-radius:4px;padding:var(--space-1);max-height:36dvh;min-height:min(13em,22dvh);overflow:auto}
  section p {margin:var(--space-3);color:var(--dim)}
  .different {color:var(--increase)}
  .equal {color:var(--good)}
  .counts {margin-top:var(--space-2);min-height:4.2em;user-select:text}
  .counts strong {display:block;color:var(--warn)}
  .bytes {color:var(--dim)}
  @media (max-height:26rem){
    dialog {padding:var(--space-2)}
    dialog[open]{grid-template-rows:auto auto minmax(2em,1fr) auto auto}
    h2{display:none}
    .filter{margin:var(--space-1) 0 0}
    section[aria-label]{min-height:0}
    .selectors button,.filter button{padding:var(--space-1) var(--space-2)}
    .counts{font-size:.91em}
    .selectors,.actions {margin:var(--space-1) 0 0}
    section {margin-top:var(--space-1)}
    .counts {min-height:0;line-height:1.2}
  }
</style>
