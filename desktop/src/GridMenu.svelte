<script module lang="ts">
  export type Action={name:string;icon?:string;hint?:string;key?:string;disabled?:boolean;checked?:boolean;separator?:boolean}
    & ({run:()=>void;submenu?:never}|{submenu:Action[];run?:never});

  export function menuKey(e:KeyboardEvent){
    return e.key==="ContextMenu" || e.shiftKey && e.key==="F10";
  }
</script>

<script lang="ts">
  import {tick} from "svelte";
  let {back,label="Table commands"}:{back:()=>void;label?:string}=$props();
  let items=$state.raw<Action[]>([]);
  let panel=$state<HTMLDivElement>();
  let location=$state<{x:number;y:number}>();
  let parent=$state.raw<{items:Action[];index:number;name:string}>();
  let opener:HTMLElement|null;
  function restore(){
    if(opener?.isConnected)opener.focus({preventScroll:true});
    else back();
  }
  export function openCell(e:MouseEvent|KeyboardEvent,actions:Action[]){
    e.preventDefault();
    if(e instanceof MouseEvent && e.button===2)return open(e.clientX,e.clientY,actions,null);
    const cell=e.target as HTMLElement;
    const rect=cell.getBoundingClientRect();
    return open(rect.left,rect.bottom,actions,cell);
  }
  export async function open(x:number,y:number,actions:Action[],origin:HTMLElement|null=document.activeElement instanceof HTMLButtonElement?document.activeElement:null){
    opener=origin;
    parent=undefined;
    items=actions;
    location={x,y};
    await position();
  }
  async function position(index?:number){
    await tick();
    if(!panel || !location)return;
    location.x=Math.max(0,Math.min(location.x,innerWidth-panel.offsetWidth-4));
    location.y=Math.max(0,Math.min(location.y,innerHeight-panel.offsetHeight-4));
    const focus=index===undefined?panel.querySelector<HTMLButtonElement>("button:enabled"):panel.querySelectorAll("button")[index];
    focus?.focus();
  }
  function up(){
    if(!parent)return;
    const {items:previous,index}=parent;
    items=previous;
    parent=undefined;
    void position(index);
  }
  function choose(item:Action,index:number){
    if(item.submenu){
      parent={items,index,name:item.name};
      items=item.submenu;
      void position(1);
    }else {location=undefined;restore();item.run();}
  }
  function keys(e:KeyboardEvent) {
    if(!panel || !panel.contains(e.target as Node))return;
    if(["Escape","Tab"].includes(e.key)){
      e.preventDefault();location=undefined;restore();
    }else if(e.key==="ArrowLeft" && parent){
      e.preventDefault();up();
    }else if(e.key==="ArrowRight" && e.target instanceof HTMLButtonElement && e.target.hasAttribute("aria-haspopup")){
      e.preventDefault();e.target.click();
    }else if(["ArrowUp","ArrowDown"].includes(e.key)){
      e.preventDefault();
      const options=[...panel.querySelectorAll<HTMLButtonElement>("button:enabled")];
      const i=options.findIndex(b=>b===document.activeElement);
      options[(options.length+i+(e.key==="ArrowUp"?-1:1))%options.length]?.focus();
    }
  }
</script>

<svelte:window onresize={()=>location=undefined} onkeydown={keys}
  onpointerdown={e=>{if(panel && !panel.contains(e.target as Node))location=undefined;}}/>
{#if location}
  <div role="menu" aria-label={parent?.name??label} bind:this={panel} style:left={location.x+"px"} style:top={location.y+"px"}>
    {#if parent}<button role="menuitem" onclick={up}>‹ Back</button>{/if}
    {#each items as item,index}
      <button role={item.checked===undefined?"menuitem":"menuitemcheckbox"} aria-checked={item.checked} class:separator={item.separator}
        aria-haspopup={item.submenu?"menu":undefined} title={item.hint} disabled={item.disabled} onclick={()=>choose(item,index)}>
        {#if item.icon}<i aria-hidden="true" style:--icon={"url('/icons/"+item.icon+".svg')"}></i>{/if}
        <span>{#if item.checked}<span aria-hidden="true">✓ </span>{/if}{item.name}</span>
        {#if item.submenu}<svg aria-hidden="true" width="14" height="14" viewBox="0 0 14 14">
          <path d="M5 3l4 4-4 4" stroke="currentColor" stroke-width="1.75" fill="none"/>
        </svg>{:else}<small>{item.key||""}</small>{/if}
      </button>
    {/each}
  </div>
{/if}
<style>
  div {position:fixed;display:block;z-index:1001;background:var(--panel);padding:4px;
       border:1px solid var(--line);box-shadow:0 4px 12px #0004;width:max-content;max-height:92dvh;max-width:96vw;overflow:auto}
  button {background:none;border:0;display:flex;justify-content:space-between;gap:var(--space-6);width:100%;min-height:var(--control-sm);text-align:left}
  button.separator {margin-top:var(--space-2)}
  div:has(i) button {position:relative;padding-left:2.45em}
  i {position:absolute;left:.6em}
  small {color:var(--dim)}
</style>
