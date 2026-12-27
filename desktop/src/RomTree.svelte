<script lang="ts">
  import {invoke} from "@tauri-apps/api/core";
  import {parameterKey,hex,type Entry,type View} from "./document";
  let {docs, favorites=$bindable([]), pin, shown, selected, disabled, choose, show, level = $bindable(5)}: {
    favorites:string[];pin?:(()=>void); docs:View[]; shown:number; selected:number; disabled:boolean; level?:number;
    choose:(id:number)=>void; show:(doc:View,index:number,action?:"toggle")=>void;
  } = $props();
  let filter = $state("");
  let scope=$state("All"),regex=$state(false);
  const byName=$derived(new Set(favorites));
  function favorite(key:string){
    favorites=byName.has(key)?favorites.filter(f=>f!==key):[...favorites,key];
  }
  let recent=$state<Record<string,number[]>>({});
  const fileKey=(doc:View)=>doc.external ? doc.path||doc.name : doc.name;
  export function record(doc:View){
    const key=fileKey(doc);
    recent[key]=[doc.active,...(recent[key]??[]).filter(i=>i!==doc.active)].slice(0,24);
  }
  let descriptions=$state.raw<string[][]>([]);
  let descriptionRevision=$state(0);
  // Search and tooltips share the same descriptions across edits and filters.
  const directory=$derived(docs.map(d=>d.tables.length+"|"+d.path+"|"+d.definition).join("\n"));
  $effect(()=>{
    void descriptionRevision;
    descriptions=[];
    if(!directory)return;
    let live=true;
    invoke<string[][]>("table_descriptions").then(rows=>{if(live)descriptions=rows;}).catch(()=>{if(live)descriptions=[];});
    return ()=>{live=false;};
  });
  let pattern = $derived.by(() => {
    if(!regex)return {test:(value:string)=>value.toLowerCase().includes(filter.toLowerCase())};
    try { return new RegExp(filter,"i"); }
    catch { return new RegExp(filter.replace(/[.*+?^${}()|[\]\\]/g,"\\$&"),"i"); }
  });
  // Only mount expanded branches for large definition libraries.
  let expanded=$state<Record<string,boolean>>({});
  let branches:HTMLDivElement;
  function toggleGroup(id:number,key:string,open:boolean){
    choose(id);
    expanded[key]=!open;
  }
  export function reset(file:string){
    // Reload can change descriptions without changing the directory signature.
    descriptionRevision++;
    delete recent[file];
    for(const key in expanded)if(key.startsWith(file+"|"))delete expanded[key];
  }
  type Leaf={entry:Entry; index:number; name:string};
  function group(tables:Entry[],id:number,only?:number[]){
    const allowed=only?new Set(only):null;
    const sections=new Map<string,Map<string,Leaf[]>>();
    for(const [index,entry] of tables.entries()){
      if(entry.hidden || entry.level>level || (allowed && !allowed.has(index)))continue;
      if(scope==="Favorites"&&!byName.has(parameterKey(entry)))continue;
      const section=entry.section??"";
      const name=section?entry.name.slice(0,-section.length-3):entry.name;
      if(filter && ![name,entry.category,section,entry.address==null?"":hex(entry.address),descriptions[id]?.[index]??""]
          .some(text=>text && pattern.test(text)))continue;
      const category=entry.category || "Uncategorized";
      if(!sections.has(section))sections.set(section,new Map());
      const groups=sections.get(section)!;
      if(!groups.has(category))groups.set(category,[]);
      groups.get(category)!.push({entry,index,name});
    }
    return sections;
  }
  function filterKeys(e:KeyboardEvent) {
    if (e.key === "Escape") { filter = ""; e.preventDefault(); }
    if(e.key!=="Enter" && e.key!=="ArrowDown")return;
    const first=branches.querySelector<HTMLButtonElement>(".entry:enabled");
    if(e.key==="Enter" && first)show(docs[Number(first.dataset.rom)],Number(first.dataset.index));
    if(e.key==="ArrowDown"){e.preventDefault();first?.focus();}
  }
  function navigate(e:KeyboardEvent){
    if(!["ArrowDown","ArrowUp","ArrowLeft","ArrowRight","Home","End"].includes(e.key))return;
    e.preventDefault();
    const button=e.currentTarget as HTMLButtonElement;
    const items=Array.from(branches.querySelectorAll<HTMLButtonElement>("button[data-depth]:enabled"));
    const i=items.indexOf(button);
    let next=i;
    if(e.key==="Home")next=0;
    if(e.key==="End")next=items.length-1;
    if(e.key==="ArrowDown")next++;
    if(e.key==="ArrowUp")next--;
    if(e.key==="ArrowRight" || e.key==="ArrowLeft"){
      const right=e.key==="ArrowRight";
      const toggle=button.dataset.depth==="0"?button.previousElementSibling as HTMLButtonElement:button;
      if(toggle.ariaExpanded===String(!right)){toggle.click();return;}
      if(right && toggle.ariaExpanded==="true")next++;
      if(!right){
        while(--next>=0 && Number(items[next].dataset.depth)>=Number(button.dataset.depth))continue;
      }
    }
    items[next]?.focus();
  }
  const icons = {"3D":"table-3d", "2D":"table-2d", Switch:"switch", Scalar:"scalar"};
</script>

<nav aria-label="Open ROMs">
  <div class="tools"><h2>ROMs</h2>
    <select aria-label="Parameter group" bind:value={scope}>
      <option>All</option><option>Favorites</option><option>Modified</option><option>Recent</option>
    </select>
    <button aria-label="Regular expression" title="Regular expression" aria-pressed={regex} onclick={()=>regex=!regex}>{regex?"Regex ✓":".*"}</button>
  </div>
  <input type="search" bind:value={filter} onkeydown={filterKeys}
    placeholder="Name, description, category, 0x…" aria-label="Filter tables" title="Search names, descriptions, categories and addresses" />
  {#if pin}<button class="pins" onclick={pin}>Pinned scalars</button>{/if}
  <div class="branches" bind:this={branches}>
    {#each docs as doc (doc.id)}
      {@const tables=doc.tables}
      {@const id=doc.id}
      {@const file=fileKey(doc)}
      {@const root=file+"|"+scope}
      {@const only=scope==="Modified"?doc.dirty_tables:scope==="Recent"?recent[file]??[]:undefined}
      {@const sections=group(tables,id,only)}
      {@const open=!!filter || (expanded[root] ?? true)}
      {@const failed=doc.regions.some(r=>r.status==="mismatch")}
      {#if !filter && scope==="All" || sections.size}
        <div class="rom">
          <div class="root">
            <button class="toggle" aria-expanded={open} disabled={!!filter} aria-label={(open?"Collapse ":"Expand ")+doc.name}
              onclick={()=>expanded[root]=!open}></button>
            <button data-testid={"rom-"+doc.id} aria-pressed={selected === doc.id} {disabled} data-depth="0" onkeydown={navigate}
              title={file} onclick={() => choose(doc.id)} class:warning={failed}>
              <i style:--icon={failed?"url('/icons/warning.svg')":"url('/icons/rom.svg')"}></i><span>{doc.name}</span>
              {#if failed}<span title="Checksum mismatch">✗</span>{/if}
              {#if doc.dirty}<span title="Unsaved changes">●</span>{/if}
            </button>
          </div>
          {#if open}
          {#each sections as [section,categories] (section)}
            {@const branch=root+"|"+section}
            {@const unfolded=!section || !!filter || (expanded[branch]??true)}
            {#if section}
              <button class="category" aria-expanded={unfolded} disabled={disabled || !!filter} title={section}
                data-depth="1" onkeydown={navigate} onclick={()=>toggleGroup(id,branch,unfolded)}>
                <span>{section}</span>
              </button>
            {/if}
            {#if unfolded}
            <div class:nested={!!section}>
            {#each categories as [category,items] (category)}
            {@const key=branch+"|"+category}
            {@const visible=!!filter || (expanded[key] ?? (scope!=="All" || !doc.external))}
            <button class="category" aria-expanded={visible} disabled={disabled || !!filter} title={category}
              data-depth={section?2:1} onkeydown={navigate}
              onclick={()=>toggleGroup(id,key,visible)}>
              <span>{category}</span>
            </button>
            {#if visible}
            {#each items as {entry,index,name} (index)}
              {@const code=parameterKey(entry)}
              {@const description=descriptions[id]?.[index]?.trim()}
              <div class="leaf">
              <button id={"entry-"+doc.id+"-"+index} data-testid={"table-"+doc.id+"-"+index}
                aria-current={shown === doc.id && doc.active === index ? "true" : undefined}
                data-depth={section?3:2} onkeydown={navigate}
                data-rom={id} data-index={index}
                {disabled} onclick={() => show(doc,index,"toggle")} class="entry"
                title={description && description!==entry.name ? entry.name+"\n"+description : entry.name}>
                <i style:--icon={"url('/icons/"+icons[entry.kind]+".svg')"}></i>
                {#if entry.locked}<i aria-label="Locked" style:--icon="url('/icons/lock.svg')"></i>{/if}
                <span>{name}</span>
                {#if doc.dirty_tables.includes(index)}<span title="Unsaved changes">●</span>{/if}
              </button>
              <button class="star" aria-label="Favorite parameter" aria-describedby={"entry-"+doc.id+"-"+index} title={byName.has(code)?"Remove favorite":"Add favorite"} aria-pressed={byName.has(code)} onclick={()=>favorite(code)}>{byName.has(code)?"★":"☆"}</button>
              </div>
            {/each}
            {/if}
            {/each}
            </div>
            {/if}
          {/each}
          {/if}
        </div>
      {/if}
    {/each}
    {#if docs.length}<p>No matching tables · {scope} · Level ≤ {level}{regex?" · Regex":""}</p>{/if}
  </div>
</nav>
<style>
  nav {
    --indent:var(--space-4);
    background:var(--panel); display:flex; flex-direction:column; min-height:0; min-width:0;
  }
  .tools,.leaf{display:flex;align-items:center}
  .tools{background:var(--bar);padding-inline:var(--space-1);min-height:var(--control-sm)}
  .tools select,.tools button {min-width:var(--control-sm);min-height:var(--control-sm)}
  .tools select{margin-left:auto;min-width:0;padding:.15em .25em;border:0;background:transparent}
  .tools button{font:1em var(--mono);padding:.12em .25em;background:none;border-color:transparent}
  .tools button[aria-pressed=true]{color:var(--link)}
  .pins{margin:0 2px .4em}
  .rom .star{width:var(--control-sm);flex:none;justify-content:center;color:var(--warn);background:none}
  .leaf:not(:hover,:focus-within) .star[aria-pressed=false]{opacity:0}
  h2 {
    font:inherit;font-weight:600;padding:0 var(--space-2);color:var(--text);background:var(--bar);
  }
  input {
    border:1px solid var(--line); border-radius:3px; background:var(--control); color:var(--text);
    margin:var(--space-2);font:inherit;padding:0 var(--space-2);min-width:0;height:max(var(--control-sm),2em);flex:none;
  }
  .branches {overflow:auto;flex:1;margin:0 var(--space-1) var(--space-1);scrollbar-width:thin}
  .root { display:flex }
  .nested { padding-left:var(--indent) }
  .rom ~ p { display:none }
  .rom button {
    display:flex;align-items:center;justify-content:flex-start;gap:var(--space-2);min-height:var(--control-sm);
    background:transparent; border:0; border-radius:0; padding:0 .25em;
    font:inherit; line-height:1.5; width:100%; min-width:0; text-align:left;
  }
  .rom .toggle {flex:none;width:var(--control-sm);padding:0;justify-content:center}
  .rom .category { padding-left:var(--indent); gap:.25em; line-height:1.333; color:var(--text) }
  button[aria-expanded]::before {
    content:""; flex:none; width:.667em; height:.667em; background:var(--dim);
    clip-path:polygon(20% 0,80% 50%,20% 100%);
  }
  button[aria-expanded=true]::before { transform:rotate(90deg) }
  .category::before { margin:0 .5em }
  .rom .entry {padding-left:calc(2 * var(--indent) + var(--space-2))}
  .rom button:enabled:hover { background:color-mix(in srgb,var(--accent) 8%,transparent) }
  .rom button:is([aria-current=true],[aria-pressed=true]) {background:color-mix(in srgb,var(--accent) 14%,transparent);box-shadow:inset 3px 0 var(--accent)}
  .rom .warning { color:var(--danger) }
  .rom .warning i {color:currentColor}
  .rom span:not([title]) { text-overflow:ellipsis; overflow:hidden; white-space:nowrap }
  .rom i {color:var(--dim);width:var(--icon-md);height:var(--icon-md)}
  p { margin:4px 8px }
</style>
