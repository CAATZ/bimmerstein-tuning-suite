<script lang="ts">
  import {fitZoom,sizeTables} from "./analysis";
  // Each layer keeps its manual zoom. Fit measures both panes from the same base font.
  let {viewport,reference,layer,font,content,fitLimit=100}:{
    viewport?:HTMLElement;reference?:HTMLElement;layer:string;font:number;content:unknown;fitLimit?:number;
  }=$props();
  let choices=$state<Record<string,number>>({});
  let zoom=$state(100), limited=$state(false);
  const choice=$derived(choices[layer]);
  // Keep the configured size if the user deliberately chose smaller type.
  const minimum=$derived(Math.min(100,Math.ceil(1000/font)));
  export function change(direction:number){
    choices[layer]=direction===0?100:direction>0?Math.min(180,Math.ceil((zoom+1)/10)*10):Math.max(minimum,Math.floor((zoom-1)/10)*10);
  }
  $effect(()=>{
    if(!viewport)return;
    const panes=reference?[viewport,reference]:[viewport];
    const tables=panes.map(p=>p.querySelector("table")!);
    const base=font, manual=choice, floor=minimum, ceiling=fitLimit;
    // Data changes can alter text widths without resizing the containers.
    void content;
    const active=viewport, peer=reference;
    const split=peer?active.closest<HTMLElement>(".panes"):null;
    function measure(){
      // Trial sizes can clamp the active scroll position before the final layout.
      const left=active.scrollLeft, top=active.scrollTop;
      // Compare both arrangements with the actual rendered labels. Observe the
      // common container so measuring the children cannot trigger another pass.
      if(split){
        split.style.flexDirection="row";
        const across=fitZoom(active,base,20,peer,ceiling);
        split.style.flexDirection="column";
        const stacked=fitZoom(active,base,20,peer,ceiling);
        split.style.flexDirection=stacked>across?"column":"row";
      }
      if(manual){
        // The zoom is fixed, but a resized split can still switch orientation.
        zoom=Math.max(floor,manual);
        sizeTables(tables,base*zoom/100);
        limited=false;
      }else{
        zoom=fitZoom(active,base,floor,peer,ceiling);
        limited=panes.some(p=>p.scrollWidth>p.clientWidth || p.scrollHeight>p.clientHeight);
      }
      if(peer){
        active.scrollTo(left,top);
        // A newly mounted reference needs the final offset even if no scroll fired.
        peer.scrollTo(active.scrollLeft,active.scrollTop);
      }
    }
    const observer=new ResizeObserver(measure);
    observer.observe(split??active,{box:"border-box"});
    document.fonts.addEventListener("loadingdone",measure);
    measure();
    return ()=>{
      observer.disconnect();
      document.fonts.removeEventListener("loadingdone",measure);
      if(split){
        split.style.flexDirection="";
        for(const table of tables)for(const cell of table.rows[0]?.cells??[])cell.style.minWidth="";
      }
    };
  });
</script>

{#if viewport}
  <div class="zoom" role="group" aria-label="Grid zoom">
    <button title="Zoom out" aria-label="Zoom out" disabled={zoom<=minimum} onclick={()=>change(-1)}>−</button>
    <button title="Reset to 100%" aria-label="Reset zoom" onclick={()=>change(0)}>{zoom}%</button>
    <button title="Zoom in" aria-label="Zoom in" disabled={zoom>=180} onclick={()=>change(1)}>+</button>
    <button aria-label="Fit" title={limited?"Fit limited by readable size. Scroll for remaining cells.":"Fit the grid to the window"}
      aria-pressed={!choice} onclick={()=>choices[layer]=0}>Fit{#if limited}<span>· scroll</span>{/if}</button>
  </div>
{/if}

<style>
  .zoom {display:flex;margin-left:auto;gap:var(--space-1);flex:none;font:1rem/1.2 var(--ui)}
  button {padding:0 var(--space-1);min-width:max(var(--control-sm),2em);height:max(var(--control-sm),2em)}
  button:nth-child(2){min-width:4em;font-family:var(--mono);font-variant-numeric:tabular-nums}
  button:last-child{min-width:3em;gap:var(--space-1)}
  @container review (width < 26em) {
    button span {font-size:.85em}
    button:nth-child(2) {min-width:2.9em}
    button:last-child {flex-direction:column;gap:0;min-width:2.3em;line-height:1;font-size:.85em}
  }
  @media(max-height:32rem),(max-width:42rem){
    .zoom{font-size:.8rem}
    button{min-width:var(--control-sm);height:max(var(--control-sm),1.8em);padding:0 var(--space-1)}
  }
</style>
