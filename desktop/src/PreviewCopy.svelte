<script lang="ts">
  import GridMenu,{menuKey,type Action} from "./GridMenu.svelte";

  let {label,whole,row}:{
    label:string;whole:()=>string;row?:(index:number)=>string;
  }=$props();
  let menu:ReturnType<typeof GridMenu>;
  let origin:HTMLTableCellElement;
  let failed=$state(false);

  async function copy(text:string){
    failed=false;
    try{await navigator.clipboard.writeText(text);}
    catch{failed=true;}
  }
  const value=(cell:HTMLTableCellElement)=>cell.dataset.copy??cell.textContent??"";
  export function context(e:MouseEvent|KeyboardEvent){
    const cell=e.target;
    if(!(cell instanceof HTMLTableCellElement) || !cell.hasAttribute("tabindex"))return;
    origin=cell;
    const actions:Action[]=[
      {name:"Copy cell",icon:"copy",key:"Ctrl+C",run:()=>copy(value(cell))}
    ];
    if(row){
      const index=(cell.parentElement as HTMLTableRowElement).sectionRowIndex;
      const text=row(index);
      actions.push({name:"Copy row",icon:"copy",run:()=>copy(text)});
    }
    actions.push({name:row?"Copy page":"Copy table",icon:"copy-table",key:"Ctrl+Shift+C",run:()=>copy(whole())});
    void menu.openCell(e,actions);
  }

  export function keys(e:KeyboardEvent){
    const cell=e.target;
    if(!(cell instanceof HTMLTableCellElement))return;
    if(menuKey(e))return context(e);
    if((e.ctrlKey||e.metaKey) && !e.altKey && e.key.toLowerCase()==="c"){
      e.preventDefault();
      void copy(e.shiftKey?whole():value(cell));
      return;
    }
    const current=cell.parentElement as HTMLTableRowElement;
    let next:Element|null|undefined;
    switch(e.key){
      case "ArrowLeft":next=cell.previousElementSibling;break;
      case "ArrowRight":next=cell.nextElementSibling;break;
      case "ArrowUp":next=current.previousElementSibling?.children[cell.cellIndex];break;
      case "ArrowDown":next=current.nextElementSibling?.children[cell.cellIndex];break;
      default:return;
    }
    e.preventDefault();
    if(next instanceof HTMLTableCellElement && next.hasAttribute("tabindex"))next.focus();
  }
</script>

{#if failed}<span role="alert">Could not copy to the clipboard.</span>{/if}
<GridMenu bind:this={menu} {label} back={()=>origin.focus({preventScroll:true})}/>

<style>
  span {margin-right:auto;align-self:center;color:var(--danger)}
</style>
