<script lang="ts">
  import {onMount} from "svelte";
  import {arranged,layoutLabel,layoutNames,type Layout,type SavedLayout} from "./layout";
  let {active,count,previous,layouts=$bindable(),favorites=$bindable(),choose,save,load,restore,close,canGraph,rom}:{
    active:Layout; count:number; previous:boolean; layouts:SavedLayout[]; favorites:string[];
    choose:(layout:Layout)=>void;save:(name:string)=>void; load:(saved:SavedLayout,reopen:boolean)=>void;
    restore:()=>void;close:()=>void;canGraph:boolean;rom:string;
  }=$props();
  let dialog:HTMLDialogElement;
  let name=$state("");
  const duplicate=$derived(layouts.some(l=>l.name.toLowerCase()===name.trim().toLowerCase()));
  const cards=$derived([...layoutNames].sort((a,b)=>Number(favorites.includes(b))-Number(favorites.includes(a))));
  function thumbnail(layout:Layout){
    if(layout==="Studio" || layout==="Cascade")return [0,1,2].slice(0,count||3).map((i)=>({
      x:i*(layout==="Studio"?27:12),y:i*10,width:layout==="Studio"?66:96,height:44
    }));
    const n=layout==="Focus"?1:layout==="Table + graph"?Math.max(2,count):count||2;
    return arranged(layout,Array(n).fill("grid"),120,64,.7,{}).rects;
  }
  function run(action:()=>void){dialog.close();action();}
  function star(layout:string){
    favorites=favorites.includes(layout)?favorites.filter(n=>n!==layout):[...favorites,layout];
  }
  onMount(()=>dialog.showModal());
</script>

<dialog aria-labelledby="arrange-title" bind:this={dialog} onclose={close}>
  <header>
    <h1 id="arrange-title">Arrange windows</h1>
    <small>{count} open</small>
    <button disabled={!previous} onclick={()=>run(restore)}>Restore previous</button>
    <button aria-label="Close layouts" onclick={()=>dialog.close()}>×</button>
  </header>
  <section>
    <div class="cards">
      {#each cards as layout (layout)}
        {@const favorite=favorites.includes(layout)}
        {@const disabled=layout==="Table + graph" && !canGraph || layout==="Focus" && !count}
        <div class:current={layout===active}>
          <button class="choose" aria-label={layoutLabel(layout)} aria-pressed={layout===active} {disabled}
            title={disabled?"Select a table or curve first":layout.startsWith("Compare")?"Arrange matching tables first, without comparing values":layoutLabel(layout)} onclick={()=>run(()=>choose(layout))}>
            <svg viewBox="0 0 120 64" aria-hidden="true">
              {#each thumbnail(layout) as r,i}
                <g transform={"translate("+r.x+" "+r.y+")"}>
                  <rect width={r.width} height={r.height} rx="3"/>
                  <rect class:lead={!i} class="top" x="2" y="2" width={r.width-4} height="5" rx="1.5"/>
                  {#if i===1 && (layout==="Table + graph" || layout==="Automatic")}
                    <path d={"M5 "+(r.height-6)+" q 7 -16 15 -9 t 14 -5 t 12 -1"} fill="none"/>
                  {:else if layout==="Automatic" && i===2}
                    <circle cx={r.width/2} cy={r.height/2+3} r="6"/>
                  {:else}
                    {#each [0,1,2] as line}<line x1="6" x2={r.width-6} y1={12+line*(r.height-13)/3} y2={12+line*(r.height-13)/3}/>{/each}
                  {/if}
                </g>
              {/each}
            </svg>
            {layoutLabel(layout)}
          </button>
          <button class="star" aria-pressed={favorite} aria-label={"Favorite "+layoutLabel(layout)} title="Pin to the front" onclick={()=>star(layout)}>{favorite?"★":"☆"}</button>
        </div>
      {/each}
    </div>
    <p>Automatic fits open windows. Drag a title to swap panels, drag a divider to resize or double-click a title to maximize. Freeform lets you move windows freely. For file differences, use Compare → Compare BINs…</p>
    {#if layouts.length}
      <h2>Saved layouts</h2>
      {#each layouts as entry,i}
        <div class="saved">
          <button class="named" title={entry.panes.map(p=>p.name+(p.chart?" (chart)":"")).join(" · ")} onclick={()=>run(()=>load(entry,false))}>{entry.name}</button>
          <small>{entry.panes.length} panels</small>
          <button disabled={!rom} title={"Reopen matching parameters in "+rom} onclick={()=>run(()=>load(entry,true))}>Open group</button>
          <button aria-label={"Remove "+entry.name} onclick={()=>layouts=layouts.filter((_,index)=>i!==index)}>×</button>
        </div>
      {/each}
    {/if}
  </section>
  <form onsubmit={e=>{e.preventDefault();if(count && name.trim())run(()=>save(name.trim()));}}>
    <input aria-label="Layout name" bind:value={name} placeholder="Name this layout and parameter group" disabled={!count}/>
    <button class="primary" disabled={!count || !name.trim()}>{duplicate?"Update layout":"Save layout"}</button>
  </form>
</dialog>
<style>
  dialog{width:min(57em,94vw);padding:0;overflow:hidden}
  dialog[open]{display:flex;flex-direction:column;max-height:92dvh}
  header,form,.saved{display:flex;gap:.6em;align-items:center;padding:.8em 1em}
  h1{font-weight:600;font-size:1.22em}
  header small{margin-right:auto}
  section{overflow:auto;min-height:0;padding:1em}
  .cards{display:grid;gap:.67em;grid-template-columns:repeat(auto-fit,minmax(min(11em,100%),1fr))}
  .cards div{position:relative}
  .choose{width:100%;height:100%;flex-direction:column;gap:.55em;padding:1em .8em .6em;font-weight:500}
  .choose[aria-pressed=true]{border-color:var(--accent);box-shadow:inset 0 0 0 1px var(--accent)}
  .star{position:absolute;top:0;right:0;border:0;color:var(--dim);background:transparent;font-size:1.2em;padding:0;min-width:var(--control-sm);min-height:var(--control-sm)}
  .star[aria-pressed=true]{color:var(--warn)}
  svg{width:74%;max-height:6em;overflow:visible;fill:var(--panel);stroke:var(--dim)}
  .top{fill:var(--dim);stroke:none}
  .top.lead{fill:var(--accent)}
  path,circle{stroke:var(--chart);stroke-width:2}
  line{stroke:var(--line)}
  p,small{color:var(--dim);line-height:1.5}
  .saved{padding:.3em 0}
  .named{flex:1;min-width:0;justify-content:start;overflow-wrap:anywhere}
  form{background:var(--bar)}
  input{flex:1;min-width:0;position:static;background:var(--bg);color:inherit;border:1px solid var(--line);border-radius:4px;font:inherit;padding:.42em .6em}
  @media(max-height:420px){header,form{padding:.4em .7em}svg{max-height:3.5em}}
  @media(max-width:560px){header{flex-wrap:wrap}header small,.saved small{display:none}h1{flex:1}.cards{grid-template-columns:repeat(2,1fr)}}
</style>
