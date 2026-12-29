<script lang="ts">
  import {openPopover} from "./popovers";
  import { dockSizes, paletteNames, paletteLabel, setTheme } from "./theme";
  import { onMount, tick } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import Welcome from "./Welcome.svelte";
  import Definitions from "./Definitions.svelte";
  import CompareImages from "./CompareImages.svelte";
  import TableJump from "./TableJump.svelte";
  import GridMenu from "./GridMenu.svelte";
  import Analysis from "./Analysis.svelte";
  import MafTransfers from "./MafTransfers.svelte";
  import Commands from "./Commands.svelte";
  import MenuBar from "./MenuBar.svelte";
  import Updates from "./Updates.svelte";
  let updates:ReturnType<typeof Updates>;
  let updateAvailable=$state(false);
  let skipBox:HTMLDialogElement,installBox:HTMLDialogElement;
  let skipReason=$state("");
  import CorrectionReview from "./CorrectionReview.svelte";
  import BitEditor from "./BitEditor.svelte";
  import SwitchEditor from "./SwitchEditor.svelte";
  import Inspector from "./Inspector.svelte";
  import WindowFrame from "./WindowFrame.svelte";
  import LayoutGallery from "./LayoutGallery.svelte";
  import {arranged, layoutNames, type Divider, type Layout, type Ratios, type SavedLayout} from "./layout";
  import DocumentTitle from "./DocumentTitle.svelte";
  import Toolbars from "./Toolbars.svelte";
  import {editSteps,stepKey} from "./edit-steps";
  import TableHeader from "./TableHeader.svelte";
  import {layoutLabel} from "./layout";
  import { compactComparison, fitGrid, measure, studio, arrange, minimizedHeight, elideMiddle, label as formatValue, type Placement } from "./workspace";
  import { protectGridEdges } from "./grid-edges";
  import {scaleLabels} from "./numeric";
  import { editSummary, sparseArea, comparisonDetail, rectangle, regionText, type ImportMode, type Operation, apply, patched, type Applied, documents, heat, read, palettes, type Palette, type Action, type Position, type View, type Value } from "./document";

  import {comparisonIssue,home,sameUnit,type ChartSource} from "./chart";
  import Surface from "./Surface.svelte";
  import Curve from "./Curve.svelte";
  import PinnedScalars from "./PinnedScalars.svelte";
  import {parameterKey} from "./document";
  import RomTree from "./RomTree.svelte";
  import TableChooser from "./TableChooser.svelte";
  import TableImport from "./TableImport.svelte";
  import {selectionText as copyCells,type CopyFormat} from "./selection";
  import {differences as compareCells, outline, type Reference} from "./document";

  // Rust returns immutable snapshots. Only replacement and window state are reactive.
  let nextUid=0;
  class Tab {
    readonly uid=++nextUid;
    view = $state.raw<View>()!;
    // Keep unchanged labels stable when an edit replaces the snapshot.
    step=$derived(this.view.step);
    unit=$derived(this.view.unit);
    label=$derived(this.view.table+(this.unit && this.unit!=="-"?" ("+this.unit+")":""));
    id = $state(0);
    index=$state(0);
    flagBit=$state<number>();
    kind=$derived(this.view.tables[this.index].kind);
    refreshing?:number;
    reference=$state.raw<Reference>();
    // A temporary local view must leave the paired or table comparison intact.
    localMode=$state<string>();
    tableMode=$state("Values");
    displayMode=$derived(this===currentTab?comparisonMode:this.localMode??(this.reference?this.tableMode:undefined));
    pasted=$state.raw<Map<number,string>>();
    pasteDepth=0;
    placement = $state<Placement>({mode:"normal"});
    point = $state.raw<Position>({row:0,col:0});
    hasCursor = $state(false);
    anchor = $state.raw<Position|null>(null);
    // Ctrl navigation and right-click can move the cursor independently of the range.
    rangeEnd = $state.raw<Position|null>(null);
    sparse = $state.raw<Set<number>|null>(null);
    raw = $state(false);
    delta=$derived.by(()=>{
      const ref=this.localMode?"original":this.reference??(this===currentTab && compare && !pairIssue && this.kind!=="Switch"
        ?{name:"Source",cells:compare.cells,issue:""}:undefined);
      return ref?compareCells(this.view,ref,this===currentTab?raw:this.raw,this.displayMode==="Percent",light):undefined;
    });
    open = $state(true);
    chart = $state(false);
    chartPlace = $state<Placement>({mode:"normal"});
    chartLayer = $state(0);
    camera=$state.raw(home);
    layer = $state(0);
    gridWidth = $state(0);
    gridHeight = $state(0);
    clientWidth = $state(0);
    clientHeight = $state(0);
    scroll?:HTMLDivElement;
    titleHeight = $state(0);
    switchHeight = $state(0);
    zoom = $state<number>(); // No manual override means Fit.
    size = $derived(windowSize(this,this===currentTab));
    gridSize = $derived.by(():ReturnType<typeof fitGrid>=>{
      if((this===currentTab || this===peer) && sharedGrid)return sharedGrid;
      return fitGrid(this.size,this.gridWidth,this.gridHeight,this.zoom,this.clientWidth,this.clientHeight);
    });
    constructor(doc:View) {
      this.view=doc;
      this.id=doc.id;
      this.index=doc.active;
      if(doc.tables[this.index].kind==="Scalar")this.anchor=this.point;
    }
  }
  let docs = $state.raw<View[]>([]);
  // A chart can outlive its grid. Both share a single view and selection.
  let panels = $state<Tab[]>([]);
  let tabs = $derived(panels.filter(t=>t.open));
  let charts = $derived(panels.filter(t=>t.chart));
  let jump:ReturnType<typeof TableJump>;
  let definitions:ReturnType<typeof Definitions>;
  let tree:ReturnType<typeof RomTree>;
  let tools:ReturnType<typeof Toolbars>;
  let popup:ReturnType<typeof GridMenu>;
  let startMaf=$state(false);
  let managingMaf=$state(false);
  let bitEditor=$state(false);
  let transfersDialog=$state<ReturnType<typeof MafTransfers>>();
  let bitsDialog=$state<ReturnType<typeof BitEditor>>();
  let hasLibrary=$state(false);
  let raw = $state(false);
  let colors = $state(true);
  let focus = $state(false);
  let appearance = $state("Dark");
  let lightSystem = $state(matchMedia("(prefers-color-scheme:light)").matches);
  let light = $derived(appearance === "Light" || (appearance === "System" && lightSystem));
  let compact = $state(false);
  let fontSize=$state(11);
  let paletteName=$state<Palette>("Classic Rainbow");
  let uiSize=$state(100);
  const themeChannel=new BroadcastChannel("editor-theme");
  $effect(()=>{
    const theme={appearance,uiSize};
    if(ready){
      void lightSystem;
      setTheme(theme);
      themeChannel.postMessage(theme);
    }
  });
  let showDetails = $state(true);
  // Selecting a ROM targets Save. Returning to the displayed table targets its owner.
  // Replacing the Rust snapshot after an edit doesn't change the focused window.
  let currentTab = $state.raw<Tab>();
  let shown = $derived(currentTab?.id ?? -1);
  let selected = $state(0);
  let grid = $derived(docs[shown]);
  let target = $derived(docs[selected]);
  let definitionName = $derived(target?.definition_path?.toLowerCase().endsWith(".xdf")
    ? target.definition_path.split(/[\\/]/).pop() : target?.definition);
  let pos = $state<Position>({ row: 0, col: 0 });
  // The first cell is a keyboard cursor until the user makes a selection.
  let anchor = $derived(currentTab?.anchor);
  let sparse = $derived(currentTab?.sparse);
  let selection = $derived(sparse ? sparseArea(sparse,grid.x.length) : anchor ? rectangle(anchor,currentTab?.rangeEnd??pos) : null);
  let editArea = $derived(selection ?? rectangle(pos,pos));
  let compareMode=$state("Values");
  let value = $derived(grid && read(grid, pos));
  let draft = $state<string | null>(null);
  // Retyping the same text is still an intentional fill of the selection.
  let draftTouched = $state(false);
  const pendingDraft = $derived(draft !== null && draftTouched);
  let busy = $state(false);
  // Keep the tree and status steady for a local edit. The command remains busy
  // until Rust replies, including when Save follows Enter immediately.
  let localEdit = $state(false);
  const working = $derived(busy && !localEdit);
  let mode = $derived(grid?.tables[grid.active].kind);
  let activeTab = $derived(currentTab ? tabs.indexOf(currentTab) : -1);
  let surface = $derived(currentTab?.chart ?? false);
  let chartActive = $derived(!!currentTab?.chart && currentTab.chartPlace.mode!=="minimized" && currentTab.chartLayer>currentTab.layer);
  let editable = $derived(!busy && draft === null);
  let isRaw = $derived(raw && mode !== "Switch" && value?.raw !== null);
  let numeric = $derived(mode === "2D" || mode === "3D");
  let compared = $state(false);
  let choosing = $state(false);
  let sources = $derived(docs.filter(d => d.id !== shown && d.table === grid?.table && sameUnit(d.unit,grid.unit)));
  let importMode=$state<ImportMode>("exact");
  let other = $derived(sources[0]);
  const canPair=$derived(compared || (!!grid && (!!other || tabs.length>1)));
  // The opposite visible grid is the only possible donor in a paired view.
  const donor=$derived.by(()=>{
    if(!compared || !pair.length)return;
    const partner=pair.find(w=>w.tab!==currentTab);
    if(!partner || partner.chart || chartActive)return;
    return sources.find(d=>d.id===partner.tab.id && d.active===partner.tab.index);
  });
  let compare = $derived(!currentTab?.reference && donor && donor.x.length===grid.x.length && donor.y.length===grid.y.length ? donor : undefined);
  const pairIssue=$derived(compare?comparisonIssue(grid,compare):"");
  const comparisonMode=$derived(currentTab?.localMode ?? (currentTab?.reference
    ? currentTab.reference.cells && !currentTab.reference.issue ? currentTab.tableMode : undefined
    : compare && !pairIssue && mode!=="Switch" ? compareMode : undefined));
  let sameAxes=$derived(compare && !pairIssue && compare.x.every((v,i)=>v.real===grid.x[i].real && v.text===grid.x[i].text) &&
    compare.y.every((v,i)=>v.real===grid.y[i].real && v.text===grid.y[i].text));
  let saveAfterEdit = false;
  let error = $state("");
  let replay = $state.raw<Record<string,Record<string,number>>>({});
  let overlay = $derived(grid?.channels.map((id,index) => {
    const points = index===1?grid.x:grid.y;
    const readings=id?replay[id]:undefined;
    if(!readings)return null;
    const unit=[grid.unit,grid.x_unit,grid.y_unit][index];
    const sample=Object.entries(readings).find(([label])=>sameUnit(label,unit))?.[1];
    if(sample===undefined || !Number.isFinite(sample))return {id,nearest:null};
    const nearest=index===0?null:points.reduce((best,p,i)=>Math.abs(p.real-sample)<Math.abs(points[best].real-sample)?i:best,0);
    return {id,sample,nearest};
  }) ?? []);
  let status = $state("");
  let activity=$state("Opening workspace…");
  const feedback=$derived(error?"⚠ "+error:working?activity:status);
  let editor = $state<HTMLInputElement>();
  let dialog: HTMLDialogElement;
  let commands = $state<ReturnType<typeof Commands>>();
  let analysis = $state(false);
  let studioDialog=$state<ReturnType<typeof Analysis>>();
  let closingRecording=$state(false);
  let correction=$state.raw<import("./logger").CorrectionMessage>();
  // Warnings follow the ROM and table across focus changes. ROM indices compact on close.
  const corrected = {maf:[] as Map<number,number>[], injector:[] as Map<number,number>[]};
  let level=$state(5);
  let favorites=$state<string[]>([]);
  let pinned=$state(false);
  let pinSheet=$state<ReturnType<typeof PinnedScalars>>();
  const scalarPins=$derived.by(()=>{
    if(!target||!favorites.length)return [];
    const keys=new Set(favorites);
    return target.tables.flatMap((t,i)=>t.kind==="Scalar" && !t.hidden && t.level<=level && keys.has(parameterKey(t))?[i]:[]);
  });
  async function commitScalar(index:number,text:string|null){
    if(!await run(target,{kind:"scalar",index,text},text===null?"Undone":"Applied"))throw error||"Unable to edit scalar.";
    await tick();
  }
  let dockWidth=$state(0), dockHeight=$state(0);
  let treeWidth=$state(360),infoWidth=$state(300);
  let showTree=$state(true);
  let peek=$state(false);
  let ready=$state(false);
  let width=$state(0), height=$state(0);
  let em=$state(1200);
  const scale=$derived(em/1200);
  const dock=$derived(dockSizes(dockWidth,dockHeight,scale,treeWidth,infoWidth,showTree,showDetails));
  const narrow=$derived(dockWidth<560*scale || dockHeight<165*scale);
  let inspect=$state(false);
  // At narrow widths keep the most important checksum result visible.
  const chips=$derived.by(()=>{
    const regions=target?.regions??[];
    if(regions.length<2 || dockWidth>=870*scale)return regions;
    const priority=regions.find(r=>r.status==="mismatch")
      ??regions.find(r=>r.status==="unavailable" || r.status==="off")??regions[0];
    return [priority];
  });
  function toggleInspector(){
    if(narrow){peek=false; inspect=!inspect;}
    else showDetails=!showDetails;
  }
  let layer=$state(0);
  let sizing=$state(false);
  const preferences=()=>({appearance,compact,viridis:paletteName==="Viridis",palette:paletteName,uiSize,colors,fontSize,level,showDetails,treeWidth,infoWidth,layout,layoutRatios,layouts,favoriteLayouts,favorites});
  let lastSaved="";
  let saving=Promise.resolve();
  function savePreferences(editor:ReturnType<typeof preferences>){
    lastSaved=JSON.stringify(editor);
    const write=saving.then(()=>invoke<void>("save_preferences",{editor}));
    saving=write.catch(()=>{lastSaved="";});
    return write;
  }
  $effect(()=>{
    if(!ready || sizing)return;
    const editor=preferences();
    if(JSON.stringify(editor)===lastSaved)return;
    void savePreferences(editor).catch(e=>error=String(e));
  });
  function windowSize(t:Tab, current:boolean):ReturnType<typeof measure> {
    const size=measure(t.view,current?raw:t.raw,compact,scale,fontSize,100/uiSize);
    if(t.kind==="Switch"){
      // Fit expanded raw details in a fresh freeform window. A manual size still wins.
      size.height=Math.max(size.height,t.switchHeight+t.titleHeight+Math.ceil(64*scale));
    }
    return size;
  }

  function zoomGrid(t:Tab,by:number|"fit") {
    if(t===peer && currentTab && sharedGrid)t=currentTab;
    t.zoom=by==="fit"?undefined:by?Math.min(220,Math.max(t.gridSize.minimum,t.gridSize.zoom+by)):100;
    if(t===currentTab)void tick().then(()=>document.querySelector<HTMLElement>(".frame.active [aria-current=true]")?.scrollIntoView({block:"nearest",inline:"nearest"}));
  }

  function numericTab(t:Tab) {
    return t.kind==="2D" || t.kind==="3D";
  }
  const canEdit=$derived(!!grid && editable && mode!=="Switch" && value.editable && !!editArea);
  const icons={"3D":"table-3d","2D":"table-2d",Switch:"switch",Scalar:"scalar"};
  let reloadBox:HTMLDialogElement;

  let recent=$state.raw<string[]>([]),closed=$state<string[]>([]);
  let changed=$state.raw<number[]>([]);
  let closingIds=$state<number[]>([]);
  const closedIndex=$derived(recent.indexOf(closed[0]));
  const unsaved=$derived(docs.filter(d=>d.dirty || (pendingDraft && d.id===shown)));
  const savable=$derived(unsaved.filter(d=>!d.reference));
  async function rememberFile(remember?:number){
    try{recent=await invoke<string[]>("recent_files",{remember});}
    catch(e){error=String(e);}
  }
  async function openRecent(index:number){
    if(!editable||index<0)return;
    activity="Opening "+(recent[index]?.split(/[\\/]/).pop() || "ROM")+"…";
    busy=true;
    error="";
    try{await definitions.recent(index);}
    catch(e){error=String(e);}
    finally{busy=false;}
  }
  let checking=false;
  async function checkDisk(){
    if(!ready||checking||busy||!docs.some(d=>d.external))return;
    checking=true;
    const files=docs;
    try{
      const ids=await invoke<number[]>("disk_changes");
      if(docs===files && changed.join()!==ids.join())changed=ids;
    }catch(e){error=String(e);}
    finally{checking=false;}
  }
  let dropQueued=$state(false);
  $effect(()=>{
    if(!dropQueued || !ready || !editable)return;
    dropQueued=false;
    const dialog=document.querySelector("dialog[open]");
    if(dialog)dialog.addEventListener("close",()=>dropQueued=true,{once:true});
    else void openImage(true,true);
  });
  async function continueSaving(){
    skipBox.returnValue="stop";
    return new Promise<boolean>(resolve=>{
      skipBox.addEventListener("close",()=>resolve(skipBox.returnValue==="skip"),{once:true});
      skipBox.showModal();
    });
  }
  async function saveFiles(ids:number[],exit=false,install=false){
    if(busy)return;
    if(draft!==null && ids.includes(shown) && !await commitDraft())return;
    const previous=selected;
    let count=0,skipped=0;
    for(const [position,id] of ids.entries()){
      if(!docs[id]?.dirty || docs[id].reference)continue;
      selected=id;
      if(!await save(undefined,false,false,true)){
        status="Saved "+count+" · Stopped at "+docs[id].name;
        if(!install && position+1<ids.length){
          skipReason=docs[id].name+" · "+(error||"Save cancelled");
          if(await continueSaving()){
            skipped++;
            error="";
            continue;
          }
        }
        if(error)error=status+" · "+error;
        return;
      }
      count++;
    }
    selected=previous;
    status="Saved "+count+" ROM"+(count===1?"":"s")+(skipped?" · "+skipped+" skipped and still open":"");
    if(exit&&!skipped)await finish(install);
  }
  async function saveAndClose(){
    closeRomBox.close();
    if(await save())await closeRom(false);
  }
  function requestReload(){
    if(!target || busy)return;
    if(target.dirty || (selected===shown && pendingDraft))reloadBox.showModal();
    else void reload(false);
  }
  async function reload(discard:boolean){
    if(!target.external)return run(target,{kind:"reopen",discard},"Reopened");
    activity="Reloading "+target.name+"…";
    busy=true;
    error="";
    try {
      let fresh=await definitions.reload(target,discard);
      if(!fresh)return;
      const {id}=fresh;
      changed=changed.filter(n=>n!==id);
      corrected.maf[id]=new Map();corrected.injector[id]=new Map();
      const owned=panels.filter(t=>t.id===id).sort((a,b)=>Number(a===currentTab)-Number(b===currentTab));
      const removed=new Set<Tab>();
      if(shown===id)draft=null;
      tree.reset(fresh.path);
      previous=undefined;
      // Reuse compatible frames, including their cursor, chart, zoom and scroll.
      // Select the focused parameter last to keep its engine history current.
      for(const t of owned){
        const old=t.view.tables[t.index];
        const matches=fresh.tables.flatMap((e,n)=>!e.hidden && e.name===old.name && e.kind===old.kind &&
          e.section===old.section && e.rows===old.rows && e.cols===old.cols?[n]:[]);
        if(matches.length!==1){removed.add(t);continue;}
        const index=matches[0];
        if(fresh.active!==index)fresh=await apply(fresh,{kind:"select",index});
        t.index=index;
        t.view=fresh;
        t.pasted=undefined;t.refreshing=undefined;
      }
      panels=panels.filter(t=>!removed.has(t));
      if(pair.some(w=>removed.has(w.tab))){compared=false;pair=[];}
      for(const t of panels)if(t.reference?.id===id)t.reference=undefined;
      update(fresh,false);
      if(currentTab && removed.has(currentTab)){
        focus=false;
        busy=false;
        raiseNext();
      }
      selected=id;
      status="Reopened · "+fresh.name+(removed.size?" · "+removed.size+" incompatible windows closed":"");
    }catch(e){error=String(e);}
    finally{busy=false;await focusGrid();}
  }
  function requestCloseRom(){
    if(!target)return;
    if(target.dirty || (selected===shown && pendingDraft))closeRomBox.showModal();
    else void closeRom(false);
  }
  function toolbar(name:string){
    if(localEdit && (name==="Save" || name==="Reload" || name==="Close")){
      if(name==="Save" && selected===shown)saveAfterEdit=true;
      return;
    }
    switch(name){
      case "Open": return openImage();
      case "Save": return save();
      case "Undo":return undo();
      case "Redo":return redo();
      case "Revert":return revert();
      case "Close": return requestCloseRom();
      case "Reload": return requestReload();
      case "Logger": return invoke("show_logger").catch(e=>error=String(e));
      case "Settings": return commands?.show("Appearance");
      case "MAF Transfer Functions": managingMaf=true; break;
      case "Layouts":gallery=true;break;
      case "Studio": toggleFreeform(); break;
      case "Compare": toggleCompare(); break;
      case "Focus": flipFocus(); break;
      case "Surface":
        if(!currentTab || !numeric)return;
        if(surface && currentTab.chartPlace.mode!=="minimized")return closeChart(currentTab);
        openChart(currentTab);
        currentTab.chartPlace.mode="normal";
        currentTab.chartLayer=++layer;
        break;
    }
  }

  type Pane={tab:Tab;chart:boolean};
  const windows=$derived([...tabs.map(tab=>({tab,chart:false})),...charts.map(tab=>({tab,chart:true}))]);
  const active=$derived(windows.find(w=>w.tab===currentTab && w.chart===chartActive));
  const title=({tab,chart}:Pane)=>tab.view.table+(chart?(tab.view.tables[tab.index].kind==="3D"?" (3D)":" (Curve)"):"")+" — "+tab.view.name;
  const key=(tab:Tab,chart=false)=>tab.uid*2+Number(chart);
  const paneKey=(p:Pane)=>key(p.tab,p.chart);
  const panePlace=(p:Pane)=>p.chart?p.tab.chartPlace:p.tab.placement;
  let gallery=$state(false);
  let layout=$state<Layout>("Automatic");
  let layoutRatios=$state.raw<Ratios>({});
  let layouts=$state.raw<SavedLayout[]>([]);
  let favoriteLayouts=$state.raw<string[]>([]);
  let order=$state.raw<number[]>([]);
  let board:HTMLDivElement;
  const effective=$derived(focus?"Focus":compared?"Compare pair":layout);
  const visible=$derived.by(()=>{
    const list=windows.filter(p=>panePlace(p).mode!=="minimized");
    const lookup=new Map(order.map((id,i)=>[id,i]));
    const rank=(p:Pane)=>lookup.get(paneKey(p))??order.length+paneKey(p);
    return list.sort((a,b)=>rank(a)-rank(b));
  });
  const automatic=$derived(layout!=="Studio" && layout!=="Cascade" && !compared && !focus);
  const reserved=$derived(windows.length>visible.length?(minimizedHeight(scale)+1)*Math.ceil((windows.length-visible.length)/Math.max(1,Math.floor(width/(216*scale)))):0);
  const arrangedBoard=$derived(arranged(layout,layout==="Studio"?[]:visible.map(p=>p.chart?"graph":numericTab(p.tab)?"grid":"compact"),width,Math.max(1,height-reserved),scale,layoutRatios));
  const slots=$derived(new Map(visible.map((p,i)=>[paneKey(p),arrangedBoard.rects[i]])));
  const maximized=$derived(visible.some(p=>panePlace(p).mode==="maximized"));
  function paneBounds(tab:Tab,chart=false){
    if(compared || focus)return compareBounds(tab,chart);
    if(layout==="Cascade" && panePlace({tab,chart}).preferred)return;
    return slots.get(key(tab,chart));
  }
  function captureLayout(){
    return {layout,layoutRatios,order,focus,compared,pair,placements:panels.map(t=>({
      tab:t,grid:$state.snapshot(t.placement),chart:$state.snapshot(t.chartPlace),layer:t.layer,chartLayer:t.chartLayer
    }))};
  }
  let previous=$state.raw<ReturnType<typeof captureLayout>>();
  // Layout history can change inside Freeform. Keep only geometry and stable pane IDs
  // for the return trip, without retaining closed tabs or reopening their charts.
  let beforeFreeform=$state.raw<{
    layout:Layout;layoutRatios:Ratios;order:number[];bounds:Map<number,Placement["preferred"]>
  }>();
  function rememberLayout(){
    previous=captureLayout();
    if(layout!=="Studio")beforeFreeform={layout,layoutRatios,order,
      bounds:new Map(windows.map(p=>[paneKey(p),panePlace(p).preferred]))};
  }
  function restorePrevious(){
    if(!previous)return;
    const saved=previous;
    rememberLayout();
    ({layout,layoutRatios,order,focus,compared,pair}=saved);
    for(const p of saved.placements){
      p.tab.placement=p.grid; p.tab.chartPlace=p.chart;
      p.tab.layer=p.layer;p.tab.chartLayer=p.chartLayer;
    }
    if(pair.some(p=>!windows.some(w=>paneKey(p)===paneKey(w)))){pair=[];compared=false;}
  }
  function split(d:Divider,event:PointerEvent){
    if(event.button!==0)return;
    event.preventDefault();
    const el=event.currentTarget as HTMLElement;
    const start=d.axis==="x"?event.clientX:event.clientY;
    const total=d.axis==="x"?width:height-reserved;
    const original=layoutRatios;
    el.setPointerCapture(event.pointerId);
    sizing=true;
    el.onpointermove=e=>{
      const value=d.fraction+((d.axis==="x"?e.clientX:e.clientY)-start)/Math.max(1,total);
      layoutRatios={...original,[d.key]:Math.max(0,Math.min(value,1))};
    };
    el.onlostpointercapture=()=>{sizing=false;el.onpointermove=null;};
  }
  function swap(source:number,x:number,y:number){
    const b=board.getBoundingClientRect();
    const ids=visible.map(paneKey);
    const index=ids.indexOf(source);
    const destination=arrangedBoard.rects.findIndex(r=>x-b.left>=r.x && x-b.left<r.x+r.width && y-b.top>=r.y && y-b.top<r.y+r.height);
    if(destination<0 || index<0 || destination===index)return;
    previous=captureLayout();
    [ids[index],ids[destination]]=[ids[destination],ids[index]];
    order=ids;
  }
  function toggleFreeform(){
    if(effective==="Studio")setLayout(beforeFreeform?.layout??"Automatic",beforeFreeform);
    else setLayout("Studio");
  }
  function setLayout(next:Layout,resume?:typeof beforeFreeform){
    rememberLayout();
    if(next==="Focus"){focus=true;return;}
    focus=compared=false;pair=[];
    layout=next;layoutRatios=resume?.layoutRatios??{};order=resume?.order??[];
    for(const t of panels){
      t.placement={mode:"normal",preferred:resume?.bounds.get(key(t))};
      t.chartPlace={mode:"normal",preferred:resume?.bounds.get(key(t,true))};
    }
    if(!resume){
      if(next==="Table + graph" && currentTab && numeric){
        currentTab.open=true;openChart(currentTab);
        if(!currentTab.chartLayer)currentTab.chartLayer=++layer;
        order=[key(currentTab),key(currentTab,true)];
      }else if(next==="Compare pair" || next==="Compare three"){
        const matches=tabs.filter(t=>t.view.table===grid?.table);
        order=[...matches,...tabs.filter(t=>!matches.includes(t))].map(t=>key(t));
      }else if(next==="Main + two" && active)order=[paneKey(active)];
    }
    if(shown<0 && panels.length)cycle(1);
  }
  function saveLayout(name:string){
    const ids=[...new Set(visible.map(p=>p.tab.id))];
    const panes=visible.map(({tab,chart})=>{
      const el=board.querySelector<HTMLElement>('[data-pane="'+key(tab,chart)+'"]');
      const manual=layout==="Studio" || layout==="Cascade";
      const place=panePlace({tab,chart});
      const rect=place.preferred??(el?.offsetWidth && el.offsetHeight && !focus && !compared && place.mode==="normal"
        ? {x:el.offsetLeft,y:el.offsetTop,width:el.offsetWidth,height:el.offsetHeight}:undefined);
      const bounds=manual && rect && width && height
        ? {x:rect.x/width,y:rect.y/height,width:rect.width/width,height:rect.height/height}:undefined;
      return {name:tab.view.table,kind:tab.view.tables[tab.index].kind,chart,bounds,zoom:tab.zoom??100,fit:tab.zoom===undefined,raw:tab===currentTab?raw:tab.raw,rom:ids.indexOf(tab.id)};
    });
    layouts=[...layouts.filter(l=>l.name.toLowerCase()!==name.toLowerCase()),{name,panes,layout,ratios:layoutRatios}];
    status="Layout saved · "+name;
  }
  async function loadLayout(saved:SavedLayout,reopen:boolean){
    const before=captureLayout();
    const targets=[target,...docs.filter(d=>d!==target)];
    const opened=new Map<number,SavedLayout["panes"][number]>();
    const missing:string[]=[];
    if(reopen){
      for(const item of saved.panes){
        const doc=targets[item.rom];
        const index=doc?.tables.findIndex(t=>!t.hidden && t.name===item.name && t.kind===item.kind)??-1;
        if(index<0 || !await show(docs[doc.id],index) || !currentTab){missing.push(item.name);continue;}
        if(item.chart)openChart(currentTab);
        currentTab.zoom=item.fit?undefined:item.zoom;
        raw=item.raw;
        opened.set(key(currentTab,item.chart),item);
      }
    }
    setLayout(saved.layout);
    previous=before;
    layoutRatios=saved.ratios;
    if(opened.size)order=[...opened.keys()];
    if(saved.layout==="Studio" || saved.layout==="Cascade"){
      for(const [i,p] of visible.entries()){
        const r=(reopen?opened.get(paneKey(p)):saved.panes[i])?.bounds;
        if(r)panePlace(p).preferred={x:Math.round(r.x*width),y:Math.round(r.y*height),width:Math.round(r.width*width),height:Math.round(r.height*height)};
      }
    }
    status=saved.name+(missing.length?" · Skipped "+missing.join(", "):" · Layout applied");
  }
  function partners(){
    const first=active;
    if(!first)return [];
    return windows.filter(w=>w!==first).map(w=>({name:title(w),run:()=>compareWith(first,w)}));
  }
  function choosePartner(button:HTMLButtonElement){
    const box=button.getBoundingClientRect();
    void popup.open(box.left,box.bottom,partners());
  }
  let pair=$state.raw<Pane[]>([]);
  function pairIndex(tab:Tab,chart=false){
    return pair.findIndex(p=>p.tab===tab && p.chart===chart);
  }
  let linkSelection=$state(true),linkScale=$state(true);
  const peer=$derived.by(():Tab|undefined=>compare?pair.find(w=>w.tab.id===compare?.id&&w.tab.index===compare?.active)?.tab:undefined);
  async function openPair(left:number,i:number,right:number,j:number){
    comparingImages=false;
    if(left===right||!await show(docs[right],j))return;
    const b=currentTab!;
    if(!await show(docs[left],i))return;
    const a=currentTab!;
    a.reference=b.reference=undefined;
    compareWith({tab:a,chart:false},{tab:b,chart:false});
    compareMode="Values";
  }
  function reversePair(){
    if(!peer)return;
    pair=[...pair].reverse();
    const {id,index}=peer;
    void show(docs[id],index);
  }
  // Index this snapshot in navigation order once, independent of cursor moves.
  const localChanges=$derived.by(()=>{
    if(!currentTab?.localMode)return;
    const ranks=new Map<Value,number>();
    const visit=(v:Value)=>{if(v.change)ranks.set(v,ranks.size+1);};
    grid.x.forEach(visit);
    grid.y.forEach(visit);
    grid.cells.forEach(row=>row.forEach(visit));
    return ranks;
  });
  const changeRank=$derived(currentTab?.hasCursor?localChanges?.get(value):undefined);
  function nextDifference(dir:number){
    if(!numeric||!editable)return;
    const count=grid.x.length+grid.y.length;
    const cols=grid.x.length, total=count+cols*grid.y.length;
    const start=pos.row===null?pos.col!:pos.col===null?cols+pos.row:count+pos.row*cols+pos.col;
    for(let step=1;step<=total;step++){
      const i=(total+start+dir*step)%total;
      const p=i<cols?{row:null,col:i}:i<count?{row:i-cols,col:null}:{row:Math.floor((i-count)/cols),col:(i-count)%cols};
      const v=read(grid,p);
      if(localChanges){
        if(!v.change)continue;
      }else if(compare){
        const other=read(compare,p);
        const differs=raw?v.raw!==other.raw||v.raw===null&&v.real!==other.real
          :v.real!==other.real||v.raw===null&&v.text!==other.text;
        if(!differs)continue;
      }else return;
      select(p);void focusGrid();return;
    }
    status="No differences in this table";
  }
  // A receiving pane can clamp or snap the mirrored offset. Don't send it back.
  const mirrored=new WeakMap<HTMLDivElement,{left:number;top:number}>();
  function gridScrolled(tab:Tab){
    const node=tab.scroll;
    if(!node)return;
    const last=mirrored.get(node);
    mirrored.delete(node);
    if(last && last.left===node.scrollLeft && last.top===node.scrollTop)return;
    syncScroll(tab);
  }
  function syncScroll(tab:Tab){
    if(!peer||!currentTab||!linkSelection||!pairedGrids)return;
    const target=tab===currentTab?peer:tab===peer?currentTab:undefined;
    if(!target)return;
    const node=tab.scroll,other=target.scroll;
    if(!node||!other)return;
    let left=node.scrollLeft,top=node.scrollTop;
    if(!linkScale){
      // Match the first visible column and fractional row across independent zooms.
      const from=tab.gridSize,to=target.gridSize;
      top=top/from.row*to.row;
      const first=Math.max(0,from.edges.findIndex(edge=>edge>node.scrollLeft+1)-1);
      left=to.edges[first];
      // A larger reference can show fewer cells. Keep a visible cursor in view
      // even when the active map fits completely and never emits a scroll event.
      if(currentTab.hasCursor){
        const {row,col}=pos;
        if(row!==null && row*from.row>=node.scrollTop-1 &&
          (row+1)*from.row<=node.scrollTop+node.clientHeight-tab.size.head+1)
          top=Math.max(top,(row+1)*to.row+target.size.head-other.clientHeight);
        if(col!==null && from.edges[col]>=node.scrollLeft-1 &&
          from.edges[col+1]<=node.scrollLeft+node.clientWidth-from.side+1){
          const minimum=to.edges[col+1]+to.side-other.clientWidth;
          if(minimum>left)left=to.edges.find(x=>x>=minimum)??to.edges[col];
        }
      }
    }
    if(other.scrollLeft===left && other.scrollTop===top)return;
    other.scrollTo(left,top);
    mirrored.set(other,{left:other.scrollLeft,top:other.scrollTop});
  }
  $effect(()=>{
    if(!peer||!currentTab)return;
    if(linkScale){peer.zoom=currentTab.zoom;peer.raw=raw;}
  });
  const pairedGrids=$derived(!focus && numeric && currentTab && peer && currentTab.kind===peer.kind &&
    currentTab.placement.mode==="normal" && peer.placement.mode==="normal");
  const sharedGrid=$derived.by(()=>{
    const a=currentTab,b=peer;
    if(!linkScale || !pairedGrids || !a || !b)return;
    // A long value can occur in a different column on each side. Fit their
    // combined requirements once, keeping both sets of labels and values local.
    const size={...a.size,side:Math.max(a.size.side,b.size.side),
      headers:a.size.headers.map((w,i)=>Math.max(w,b.size.headers[i])),
      content:a.size.content.map((w,i)=>Math.max(w,b.size.content[i]))};
    return fitGrid(size,Math.min(a.gridWidth,b.gridWidth),Math.min(a.gridHeight,b.gridHeight),
      a.zoom,Math.min(a.clientWidth,b.clientWidth),Math.min(a.clientHeight,b.clientHeight));
  });
  $effect(()=>{
    if(currentTab && (sharedGrid || !linkScale))syncScroll(currentTab);
  });
  const sharedRange=$derived.by(()=>{
    if(!linkScale||!peer||!compare||!numeric)return;
    let min=Infinity,max=-Infinity;
    for(const table of [compare,grid])for(const row of table.cells)for(const cell of row){
      const v=raw?cell.raw??cell.real:cell.real;
      min=Math.min(v,min);max=Math.max(v,max);
    }
    const [minLabel,maxLabel]=scaleLabels([min,max],6);
    return {min,max,minLabel,maxLabel};
  });
  function compareWith(a:Pane,b:Pane,sourceFirst=false){
    focus=false;
    compared=true;
    pair=sourceFirst?[b,a]:[a,b];
    for(const {tab,chart} of [b,a]){
      if(chart){tab.chartPlace.mode="normal";tab.chartLayer=++layer;}
      else {tab.placement.mode="normal";tab.layer=++layer;}
    }
    if(!a.chart && !b.chart && sources.some(s=>s.id===b.tab.id && s.active===b.tab.index)){
      a.tab.reference=b.tab.reference=undefined;
      a.tab.localMode=b.tab.localMode=undefined;
    }
  }
  function chooseDonor(id:number){
    if(!currentTab)return;
    const doc=sources.find(d=>d.id===id);
    if(!doc)return;
    let tab=panels.find(t=>t.id===id && t.index===doc.active);
    if(!tab){tab=new Tab(doc);panels.push(tab);}
    tab.open=true;
    compareWith({tab:currentTab,chart:false},{tab,chart:false},pairIndex(currentTab)!==0);
  }
  function toggleCompare(){
    focus=false;
    compared=!compared;
    pair=[];
    if(!compared)return;
    const first=currentTab;
    if(!first)return;
    if(!first.open || first.placement.mode==="minimized"){
      first.open=true;
      first.placement.mode="normal";
      first.layer=++layer;
    }
    const candidates=tabs.filter(t=>t!==first).sort((a,b)=>b.layer-a.layer);
    if(other)chooseDonor(other.id);
    else if(candidates.length)compareWith({tab:first,chart:false},{tab:candidates[0],chart:false},true);
  }
  function placement(place:Placement){
    const {layout}=place;
    return layout ? arrange(layout.kind,layout.slot,layout.count,width,height) : undefined;
  }
  function compareBounds(tab:Tab,chart=false){
    if(!compared || pair.length!==2)return;
    const index=pairIndex(tab,chart);
    if(index<0)return;
    const pane=Math.floor((width-26)/2);
    return {x:index===0?8:pane+18,y:8,width:Math.max(1,pane),height:Math.max(1,height-16)};
  }
  function restoreActive(){
    if(focus){flipFocus();return;}
    if(currentTab){
      if(chartActive)currentTab.chartPlace={mode:"normal"};
      else currentTab.placement={mode:"normal"};
    }else if(panels.length)cycle(1);
  }
  function minimizeAll(){
    for(const t of tabs)t.placement.mode="minimized";
    for(const t of charts)t.chartPlace.mode="minimized";
    raiseNext();
  }
  function arrangeWindows(kind:"Tile"|"Cascade"){
    rememberLayout();
    layout="Studio";layoutRatios={};order=[];
    focus=false;
    compared=false;
    const newestFirst=kind==="Tile" && charts.length>0;
    const ordered=[...tabs].sort((a,b)=>newestFirst?b.layer-a.layer:a.layer-b.layer);
    const plots=[...charts].sort((a,b)=>newestFirst?b.chartLayer-a.chartLayer:a.chartLayer-b.chartLayer);
    const count=ordered.length+plots.length;
    const namedSlot=(slot:number)=>({kind,slot,count});
    const gridStart=kind==="Tile"?plots.length:0;
    const plotStart=kind==="Tile"?0:ordered.length;
    ordered.forEach((t,i)=>t.placement={mode:"normal",layout:namedSlot(gridStart+i)});
    plots.forEach((t,i)=>t.chartPlace={mode:"normal",layout:namedSlot(plotStart+i)});
    if(shown<0)cycle(1);
  }
  let closeRomBox:HTMLDialogElement;
  let properties:HTMLDialogElement;
  let tableCount = $state(0);
  function showProperties(){
    tableCount=target.tables.filter(entry=>!entry.hidden).length;
    properties.showModal();
  }
  let comparingImages=$state(false);
  let closeBox: HTMLDialogElement;
  let keepEditing: HTMLButtonElement;
  let importing=$state<{source?:{id:number;active:number};mode?:ImportMode}>();
  let destination = $state("copy.bin");

  onMount(() => {
    const system = matchMedia("(prefers-color-scheme:light)");
    const update = () => lightSystem = system.matches;
    const corrections=new BroadcastChannel("logger-correction");
    corrections.onmessage=e=>{
      const kind=e.data?.kind;
      if(kind!=="maf" && kind!=="injector")return;
      if(!e.data.request)return;
      if(!grid || !editable || target.id!==shown ||  document.querySelector("dialog[open]")) {
        error="Finish editing and select the destination table, then review again from Logger.";
        corrections.postMessage({kind,error});
        return;
      }
      correction=e.data;
      corrections.postMessage({kind,opened:grid.name+" · "+grid.table});
    };
    const channel=new BroadcastChannel("logger-overlay");
    let expiry:number;
    channel.onmessage=e=>{
      replay=e.data??{};
      window.clearTimeout(expiry);
      expiry=window.setTimeout(()=>replay={},1200);
    };
    const dropped=()=>dropQueued=true;
    const timer=window.setInterval(()=>{if(!document.hidden)void checkDisk();},5000);
    window.addEventListener("focus",checkDisk);
    window.addEventListener("romdrop",dropped);
    window.addEventListener("requestclose", requestClose);
    system.addEventListener("change",update);
    return () => {
      corrections.close(); channel.close(); window.clearTimeout(expiry);
      window.clearInterval(timer);
      window.removeEventListener("focus",checkDisk);
      window.removeEventListener("romdrop",dropped);
      window.removeEventListener("requestclose",requestClose);
      themeChannel.close();
      system.removeEventListener("change",update);
    };
  });

  function resizeDock(e:PointerEvent,side:"left"|"right"){
    const handle=e.currentTarget as HTMLElement;
    const initial=side==="left"?treeWidth:infoWidth;
    sizing=true;
    handle.setPointerCapture(e.pointerId);
    handle.onpointermove=event=>{
      const delta=(event.clientX-e.clientX)/scale*(side==="left"?1:-1);
      const value=Math.min(600,Math.max(160,initial+delta));
      if(side==="left")treeWidth=value;else infoWidth=value;
    };
    handle.onlostpointercapture=()=>{sizing=false;handle.onpointermove=null;};
  }

  function goToTable() {
    if(editable)void jump.open().catch(e=>error=String(e));
  }

  function menu() {
    const arrange=editable && tabs.length+charts.length>1;
    return {
      File:[
        {name:"Open ROM…",icon:"open",run:()=>toolbar("Open"),key:"Ctrl+O",disabled:!editable},
        {name:"Recent files",disabled:!editable||!recent.length,items:recent.map((path,i)=>({name:path,run:()=>openRecent(i)}))},
        {name:"Reopen closed ROM",disabled:!editable||closedIndex<0,run:()=>openRecent(closedIndex)},
        {name:"Definition Manager…",separator:true,run:()=>definitions.show(),disabled:busy},
        {name:"MAF Transfer Functions…",icon:"maf",run:()=>managingMaf=true,disabled:busy},
        {name:"Open with options…",run:()=>commands?.show("Open"),disabled:!editable},
        {name:"Save",separator:true,icon:"save",run:()=>save(),key:"Ctrl+S",disabled:busy||!target||target.reference||target.read_only},
        {name:"Save As…",run:saveAs,key:"Ctrl+Shift+S",disabled:busy||!target||target.reference||target.read_only},
        {name:"Save Copy As…",run:()=>save(undefined,true,true),disabled:busy||!target?.external||target.reference||target.read_only},
        {name:"Save All",run:()=>saveFiles(savable.map(d=>d.id)),disabled:busy||!savable.length},
        {name:"Close ROM",separator:true,icon:"close",key:"Ctrl+W",run:requestCloseRom,disabled:busy||!target},
        {name:"Reopen",icon:"refresh",run:requestReload,key:"F5",disabled:!target||busy},
        {name:"Select checksum reference…",hint:"Choose or replace the matching full BIN for a 64 KiB MS43 partial",run:attachReference,disabled:!editable||!target?.can_reference},
        {name:"Definitions and ROM properties…",run:showProperties,disabled:!target},
        {name:"Exit",separator:true,key:"Ctrl+Q",run:requestClose}
      ],
      Edit:[
        {name:"Undo",icon:"undo",run:undo,key:"Ctrl+Z",disabled:!editable||!grid?.can_undo},
        {name:"Redo",icon:"redo",run:redo,key:"Ctrl+Y",disabled:!editable||!grid?.can_redo},
        ...clipboardItems(),
        {name:"Copy as",items:copyOptions()},
        {name:"Import into active table…",icon:"import-table",run:()=>importing={},disabled:!editable||!grid||mode==="Switch"||grid.tables[grid.active].locked},
        {name:"Edit selection…",icon:"adjust",run:()=>commands?.show("Edit"),disabled:!canEdit},
        revertSelectionItem(),
        {name:"Set revert point",separator:true,icon:"revert-flag",hint:"Set current values as Original and clear this table’s Undo and Redo",run:()=>run(grid,{kind:"checkpoint"},"Revert point set · table history cleared"),disabled:!editable||!grid},
        {name:"Revert table",icon:"undo-all",hint:"Restore the revert point or saved values and clear this table’s Undo and Redo",key:"Ctrl+Shift+Z",run:revert,disabled:!editable||!grid||grid.tables[grid.active].locked},
        {name:"Map Studio…",separator:true,icon:"map-studio",key:"Ctrl+Shift+M",run:()=>analysis=true,disabled:!editable||!numeric},
        {name:"Settings…",icon:"settings",run:()=>commands?.show("Appearance")}
      ],
      Compare:[
        ...compareItems(),
        {name:"Compare BINs…",separator:true,hint:"Compare open ROMs or inspect bytes in two files on disk",run:()=>comparingImages=true,disabled:!editable},
        {name:compared?"Unpair windows":"Pair matching tables",icon:"compare",hint:compared?"Return to the previous layout":"Show the active table beside its match in another BIN",run:toggleCompare,disabled:!editable||(!compared&&!other)}
      ],
      Logger:[{name:"Open logger",icon:"logger",key:"Ctrl+L",run:()=>invoke("show_logger").catch(e=>error=String(e))}],
      View:[
        {name:"Go to Table…",key:"Ctrl+K",run:goToTable,disabled:!editable},
        {name:"ROMs",checked:narrow?peek:showTree,run:()=>{
          focus=false;
          if(narrow){peek=!peek;inspect=false;}else showTree=!showTree;
        }},
        {name:"Cell Inspector",checked:narrow?inspect:showDetails,run:toggleInspector},
        {name:"Panel widths",disabled:narrow||focus||!docs.length,items:[
          {name:"Widen ROMs",disabled:!showTree||treeWidth>=600,run:()=>treeWidth=Math.min(600,treeWidth+32)},
          {name:"Narrow ROMs",disabled:!showTree||treeWidth<=160,run:()=>treeWidth=Math.max(160,treeWidth-32)},
          {name:"Widen Inspector",disabled:!showDetails||infoWidth>=600,run:()=>infoWidth=Math.min(600,infoWidth+32)},
          {name:"Narrow Inspector",disabled:!showDetails||infoWidth<=160,run:()=>infoWidth=Math.max(160,infoWidth-32)},
          {name:"Reset panel widths",separator:true,run:()=>{treeWidth=360;infoWidth=300;}}
        ]},
        {name:"ROM Properties…",run:showProperties,disabled:!target},
        {name:"User Level",items:[1,2,3,4,5].map(n=>({name:"Level "+n,checked:n===level,run:()=>level=n}))},
        {name:"Commands…",separator:true,key:"Ctrl+P",run:()=>commands?.show("Commands"),disabled:!editable},
        {name:"Theme…",run:()=>commands?.show("Appearance")},
        {name:"Fit table to window",separator:true,checked:numeric && currentTab?.zoom===undefined,disabled:!numeric,run:()=>currentTab && zoomGrid(currentTab,"fit")},
        {name:"Zoom in",key:"Ctrl++",disabled:!numeric,run:()=>currentTab && zoomGrid(currentTab,10)},
        {name:"Zoom out",key:"Ctrl+−",disabled:!numeric,run:()=>currentTab && zoomGrid(currentTab,-10)},
        {name:"Reset grid zoom",key:"Ctrl+0",disabled:!numeric,run:()=>currentTab && zoomGrid(currentTab,0)},
        {name:"Compact layout",checked:compact,run:()=>compact=!compact}
      ],
      Window:[
        {name:"Arrange windows…",run:()=>gallery=true},
        {name:"Restore previous layout",run:restorePrevious,disabled:!previous},
        {name:"Freeform",separator:true,checked:effective==="Studio",run:toggleFreeform,key:"Ctrl+Alt+1"},
        {name:"Pair windows",checked:compared,run:toggleCompare,key:"Ctrl+Alt+2",disabled:!editable||!canPair},
        {name:"Focus",run:flipFocus,key:"Ctrl+Alt+3"},
        {name:"Pair with…",disabled:!arrange||!active,items:partners()},
        {name:"Tile",separator:true,run:()=>arrangeWindows("Tile"),disabled:!arrange},
        {name:"Cascade",run:()=>arrangeWindows("Cascade"),disabled:!arrange},
        {name:"Minimize all",run:minimizeAll,disabled:!editable||!grid},
        {name:"Restore all",run:()=>setLayout("Studio"),disabled:!panels.length},
        {name:"Restore active window",run:restoreActive,disabled:!grid},
        {name:"Show curve",run:()=>toolbar("Surface"),disabled:mode!=="2D"},
        {name:"Next window",separator:true,run:()=>cycle(1),key:"Ctrl+Tab",disabled:!arrange},
        {name:"Previous window",run:()=>cycle(-1),key:"Ctrl+Shift+Tab",disabled:!arrange},
        {name:"Close active window",run:closeActive,key:"Ctrl+F4",disabled:!grid||!editable},
        {name:"Close All Windows",disabled:!panels.length||!editable,run:()=>{
          panels=[];pair=[];focus=false;compared=false;currentTab=undefined;
        }},
        ...windows.map((w,i)=>({name:(i<9?(i+1)+" ":"")+title(w),separator:i===0,checked:w===active,
          disabled:busy,run:()=>w.chart?raiseChart(w.tab):activate(i)}))
      ],
      Help:[
        {name:"Software updates…",hint:"Check for updates and review release notes",run:()=>updates.open()},
        {name:"User Manual",run:()=>commands?.show("User Manual")},
        {name:"Keyboard Shortcuts",key:"F1",run:()=>commands?.show("Keyboard Shortcuts")},
        {name:"About BimmerStein Tuning Suite",run:()=>commands?.show("About")},
      ]
    };
  }

  async function closeRom(discard:boolean){
    if(busy || !target)return;
    activity="Closing "+target.name+"…";
    const {id,revision,table}=target;
    busy=true; error="";
    closeRomBox.close();
    try{
      const generation=await invoke<number>("close_rom",{id,revision,table,discard});
      if(target.external)closed=[target.path,...closed.filter(path=>path!==target.path)].slice(0,12);
      previous=undefined;
      changed=changed.filter(n=>n!==id).map(n=>n>id?n-1:n);
      for(const flags of Object.values(corrected))flags.splice(id,1);
      const fresh=docs.filter(d=>d.id!==id).map((d,id)=>({...d,id,revision:generation}));
      const remap=(old:number)=>old>id?old-1:old;
      pair=[];
      const lostActive=shown===id;
      if(lostActive)draft=null;
      const remaining=panels.filter(t=>t.id!==id);
      for(const t of remaining) {
        t.id=remap(t.id);
        t.view={...t.view,id:t.id,revision:generation};
        if(t.refreshing!==undefined)refreshTable(t,fresh[t.id]);
        const ref=t.reference;
        if(ref){
          if(ref.id===id)t.reference=undefined;
          else setReference(t,fresh[remap(ref.id)],ref.index);
        }
      }
      panels=remaining;
      docs=fresh;
      if(lostActive)currentTab=undefined;
      selected=shown>=0?shown:Math.max(0,Math.min(id,fresh.length-1));
      compared=false;
      status="ROM closed";
      if(lostActive){busy=false;raiseNext();}
    }catch(e){error=String(e);} finally{busy=false;await focusGrid();}
  }

  async function attachReference(){
    if(busy || !target?.external)return false;
    activity="Checking reference for "+target.name+"…";
    const {id,revision,table}=target;
    busy=true; error="";
    try{
      const doc=await invoke<View|null>("attach_reference",{id,revision,table});
      if(doc){update(doc);status="Checksum reference verified · "+doc.name;}
      return !!doc;
    }catch(e){error=String(e);}finally{busy=false;}
  }

  let checkingClose=$state(false);
  async function requestClose() {
    if (busy) { error="Finish the current operation before closing."; return; }
    if(analysis){studioDialog?.requestExit();return;}
    if(bitsDialog && !bitsDialog.canLeave())return;
    if(transfersDialog && !transfersDialog.canLeave())return;
    if(pinned && !pinSheet?.canLeave())return;
    if(closeBox.open || skipBox.open || installBox.open || checkingClose)return;
    checkingClose=true;
    try{closingRecording=await invoke<boolean>("recording_active");}
    catch(e){error=String(e);return;}
    finally{checkingClose=false;}
    if (unsaved.length || closingRecording) {
      closingIds=savable.map(d=>d.id);
      await tick();
      closeBox.showModal();
      keepEditing.focus();
    }
    else void finish();
  }
  async function requestInstall(){
    if(busy || checkingClose || document.querySelector("dialog[open]")){
      error="Finish the current operation before installing.";return;
    }
    if(unsaved.length || draft!==null){
      installBox.showModal();
      return;
    }
    await finish(true);
  }
  async function finish(install=false) {
    try {
      await saving;
      if(install && (busy || draft!==null || unsaved.length || document.querySelector("dialog[open]"))){
        error="Resolve the remaining edits before installing.";return;
      }
      if(install){busy=true;activity="Verifying update before closing…";}
      await invoke("finish",{install});
    } catch(e) { if(install){busy=false;activity="";} error = String(e); }
  }

  onMount(() => {
    // Measure cells after the bundled font has loaded, falling back to the system mono font.
    const font=document.fonts.load('15px "JetBrains Mono"').catch(()=>undefined);
    const saved=invoke<[ReturnType<typeof preferences>,boolean,string|null]>("preferences");
    Promise.all([documents(),saved,font]).then(async ([initial,[settings,library,recovery]])=>{
      ({appearance,compact,palette:paletteName,uiSize,colors,fontSize,level,showDetails,treeWidth,infoWidth,layout,layoutRatios,layouts,favoriteLayouts,favorites}=settings);
      if(!layoutNames.includes(layout) || layout==="Focus")layout="Automatic";
      lastSaved=JSON.stringify(preferences());
      hasLibrary=library;
      docs=initial;
      const first=docs[0];
      if(first && !first.external)present(first);
      else if(first)selected=docs.length-1;
      status="Ready";
      ready=true;
      await rememberFile();
      for(const doc of initial)if(doc.external)await rememberFile(doc.id);
      if(!initial.length)await openImage(true);
      if(recovery)error=recovery;
      if(!grid && document.activeElement===document.body)document.querySelector<HTMLInputElement>("nav input")?.focus();
    }).catch(e=>error=String(e));
  });

  async function focusGrid(reveal=true) {
    await tick();
    if (draft !== null) editor?.focus();
    else if(!document.activeElement?.matches('.frame table [tabindex="0"]')){
      const cell=document.querySelector<HTMLElement>('.frame.active .overview,.frame table [tabindex="0"]');
      // Keep the linked cell visible without taking the camera's + and arrow keys.
      const plot=chartActive?document.querySelector<HTMLElement>(".frame.active [data-testid=plot]"):null;
      (plot?.offsetWidth?plot:cell)?.focus({preventScroll:true});
      if(reveal)cell?.scrollIntoView({block:"nearest",inline:"nearest"});
    }
  }

  // Save and reload replace original values too. If a second action overtakes
  // a full read, finish the latest read before accepting incremental updates.
  function refreshTable(tab:Tab, doc:View) {
    const {id,revision,tables,dirty_tables,checkpoints,since_checkpoint,name,path}=doc;
    tab.refreshing=revision;
    invoke<Pick<View,"x"|"y"|"cells">|null>("window_table",{id,index:tab.index,revision}).then(data=>{
      if(data && tab.id===id && tab.refreshing===revision){
        tab.view={...tab.view,...data,tables,dirty_tables,checkpoints,since_checkpoint,name,path,revision};
        tab.refreshing=undefined;
      }
    }).catch(e=>{if(docs[id]?.revision===revision)error=String(e);});
  }

  // Read a closed table without changing either ROM's active table or undo stack.
  function setReference(tab:Tab,doc:View,index:number) {
    const {id,revision}=doc;
    const entry=doc.tables[index];
    const name=[doc.name,entry.section,entry.name].filter(Boolean).join(" / ");
    type SourceData=Pick<View,"cells"|"unit"|"x_unit"|"y_unit">;
    const reference=(data?:SourceData)=>({
      id,index,name:"By position · "+name+(data?.unit?" · "+data.unit:""),cells:data?.cells,
      issue:data?comparisonIssue(tab.view,data):""
    });
    const ref=reference(index===doc.active?doc:undefined);
    tab.reference=ref;
    if(!ref.cells)invoke<SourceData|null>("window_table",{id,index,revision}).then(data=>{
      if(tab.reference===ref && data)tab.reference=reference(data);
    }).catch(e=>{if(tab.reference===ref){tab.reference=undefined;error=String(e);}});
  }

  // Selecting a different window alone changes no values.
  function update({patches,pasted,...doc}:Applied, refresh=true) {
    const next=docs.slice();
    next[doc.id]=doc;
    docs=next;
    for(const tab of panels){
      const ref=tab.reference;
      if(ref?.id===doc.id && (refresh || !ref.cells))setReference(tab,doc,ref.index);
      if(tab.id!==doc.id)continue;
      if(tab.index===doc.active){
        tab.refreshing=undefined;
        tab.view=doc;
        if(pasted){
          const width=doc.x.length;
          tab.pasteDepth=doc.undo_depth;
          tab.pasted=outline(pasted,width);
          if(pasted.length && tab===currentTab){
            const cells=new Set(pasted);
            const {top,right,bottom,cells:sparseCells}=sparseArea(cells,width);
            const first=pasted.reduce((a,b)=>Math.min(a,b));
            pos={row:top,col:first%width};
            tab.rangeEnd=null;
            tab.anchor={row:bottom,col:right};
            tab.sparse=sparseCells?cells:null;
          }
        }else if(doc.undo_depth<tab.pasteDepth)tab.pasted=undefined;
      }else if(refresh || tab.refreshing!==undefined){
        const changes=patches?.[tab.index];
        if(changes && !tab.view.flags && !tab.view.word && tab.refreshing===undefined){
          tab.view={...tab.view,...patched(tab.view,changes),dirty_tables:doc.dirty_tables,checkpoints:doc.checkpoints,since_checkpoint:doc.since_checkpoint,revision:doc.revision};
        }else refreshTable(tab,doc);
      }
    }
  }

  function rememberPosition(){
    if(!currentTab)return;
    currentTab.point={...pos};
    currentTab.raw=raw;
  }

  function present(doc:View,chart=false,fromTree=false){
    rememberPosition();
    tree.record(doc);
    for(const p of windows)if(panePlace(p).mode==="maximized" && (p.tab.id!==doc.id || p.tab.index!==doc.active || p.chart!==chart))panePlace(p).mode="normal";
    peek=false;
    inspect=false;
    update(doc,false);
    let next=panels.find(t=>t.id===doc.id && t.index===doc.active);
    const opening=!next?.open;
    if(!next){
      next=new Tab(doc);
      panels.push(next);
    }
    if(chart)next.chartLayer=++layer;
    else{
      next.open=true;
      if(next.placement.mode==="minimized")next.placement.mode="normal";
      next.layer=++layer;
    }
    pos={...next.point};
    currentTab=next;
    selected=doc.id;
    raw=next.raw;
    if(pairIndex(next,chart)<0){compared=false;pair=[];}
    importMode="exact";
    status=doc.table+" · "+doc.name;
    void tick().then(()=>{
      if(chartActive || currentTab!==next)return;
      if(opening && numeric){
        const detail=document.querySelector<HTMLElement>(".frame.active .summary");
        if(detail){detail.focus({preventScroll:true});return;}
        if(doc.external && fromTree){
          const entry=document.querySelector<HTMLButtonElement>("nav .entry[aria-current=true]");
          if(entry?.offsetWidth){entry.focus();return;}
        }
      }
      void focusGrid();
    });
  }

  async function show(doc:View,index=doc.active,action:"open"|"toggle"|"chart"="open") {
    if(busy)return false;
    const fromTree=!!document.activeElement?.closest("nav");
    if(draft!==null){
      if(!await commitDraft())return false;
      doc=docs[doc.id];
    }
    // Only direct tree activations toggle. A chart can outlive its table.
    if(action==="toggle"){
      const i=tabs.findIndex(tab=>tab.id===doc.id && tab.index===index);
      if(i>=0){
        closeTab(i);
        return true;
      }
    }
    busy=true;
    error="";
    try{
      activity="Opening "+doc.tables[index].name+"…";
      const fresh=index===doc.active?doc:await apply(doc,{kind:"select",index});
      present(fresh,action==="chart",fromTree);
      return true;
    }catch(e){error=String(e);return false;}
    finally{busy=false;}
  }

  $effect(()=>{
    void currentTab;
    void chartActive;
    const active=document.querySelector<HTMLElement>(".tabs .active");
    const strip=active?.parentElement;
    if(!active || !strip)return;
    // Resize only. Browsing the strip by hand must not force it back.
    const reveal=()=>active.scrollIntoView({block:"nearest",inline:"nearest"});
    const observer=new ResizeObserver(reveal);
    observer.observe(strip);
    observer.observe(active);
    reveal();
    return ()=>observer.disconnect();
  });

  function activate(index:number){
    if(!tabs.length)return;
    const tab=tabs[(index+tabs.length)%tabs.length];
    if(tab===currentTab){
      if(tab.placement.mode==="minimized")tab.placement.mode="normal";
      if(chartActive){
        if(tab.chartPlace.mode==="maximized")tab.chartPlace.mode="normal";
        tab.layer=++layer;
      }
      selected=shown;
      return true;
    }
    return show(docs[tab.id],tab.index);
  }

  function raiseNext(){
    rememberPosition();
    currentTab=undefined;
    compared=false;
    const front=tabs.filter(t=>t.placement.mode!=="minimized").sort((a,b)=>b.layer-a.layer)[0];
    const plot=charts.filter(t=>t.chartPlace.mode!=="minimized").sort((a,b)=>b.chartLayer-a.chartLayer)[0];
    if(plot && (!front || plot.chartLayer>front.layer))void raiseChart(plot);
    else if(front)void show(docs[front.id],front.index);
  }
  function minimize(i:number){
    if(!editable)return;
    const current=i===activeTab;
    tabs[i].placement.mode="minimized";
    if(current)raiseNext();
  }
  async function cycle(direction:number){
    const count=tabs.length+charts.length;
    if(!count)return;
    const index=chartActive && currentTab ? tabs.length+charts.indexOf(currentTab) : activeTab;
    const next=(index+direction+count)%count;
    if(next<tabs.length){
      if(await activate(next))await focusGrid();
    }else{
      const chart=charts[next-tabs.length];
      await raiseChart(chart);
      await tick();
      if(chart!==currentTab || !chartActive)return;
      const plot=document.querySelector<HTMLElement>(".frame.active .overview,.frame.active [data-testid=plot]");
      (plot ?? document.querySelector<HTMLElement>(".tabs .active button"))?.focus({preventScroll:true});
    }
  }
  function closeActive(){
    if(chartActive && currentTab)closeChart(currentTab);
    else closeTab(activeTab);
  }
  function closeChart(tab:Tab,minimize=false){
    if(!minimize)previous=undefined;
    const active=tab===currentTab && chartActive;
    if(active && !editable)return;
    if(pairIndex(tab,true)>=0){pair=[];compared=false;}
    if(minimize)tab.chartPlace.mode="minimized";
    else{
      tab.chart=false;
      if(!tab.open)panels=panels.filter(t=>t!==tab);
    }
    if(active)raiseNext();
  }
  function closeTab(i:number){
    if(!editable || i<0)return;
    previous=undefined;
    const tab=tabs[i];
    const active=tab===currentTab && !chartActive;
    if(pairIndex(tab)>=0){pair=[];compared=false;}
    tab.open=false;
    if(!tab.chart)panels=panels.filter(t=>t!==tab);
    if(active)raiseNext();
  }

  let activation:Promise<boolean> | undefined;
  async function editPoint(i:number,p:Position){
    await activation;
    if(i!==activeTab)return;
    if(!same(p))select(p);
    await begin();
  }

  // Resolve the pointer against the whole table, including cells beyond the
  // viewport. Qt reveals the new current cell once per move, even outside.
  function dragSelection(cell:HTMLTableCellElement,tab:Tab,p:Position,pointerId:number,pressedInside:boolean) {
    const body=cell.closest("tbody")!;
    const rows=body.rows;
    const cells=rows[0].cells;
    cell.setPointerCapture(pointerId);
    body.classList.add("selecting");
    function finishPress(){
      if(!pressedInside)return;
      pressedInside=false;
      tab.rangeEnd=null;
      tab.anchor=p;
      tab.sparse=null;
    }
    cell.onpointermove=e=>{
      if(e.pointerId!==pointerId || !(e.buttons&1) || currentTab!==tab || busy || draft!==null)return;
      const bounds=body.getBoundingClientRect();
      const index=Math.floor((e.clientY-bounds.top)*rows.length/bounds.height);
      const row=Math.max(0,Math.min(rows.length-1,index));
      // Column widths vary with values and labels. Skip the sticky row header.
      let col=0;
      while(col<cells.length-2 && e.clientX>=cells[col+1].getBoundingClientRect().right)col++;
      if(same({row,col}))return;
      finishPress();
      select({row,col},true);
      void focusGrid();
    };
    cell.onlostpointercapture=()=>{
      finishPress();
      body.classList.remove("selecting");
      cell.onpointermove=cell.onlostpointercapture=null;
    };
  }

  async function pick(i:number,p:Position,e:PointerEvent){
    if(e.button===2 && editable){e.preventDefault();return;}
    if(e.button!==0 || !e.isPrimary || busy || draft!==null)return;
    // A plot and its grid share a Tab. Even clicking inside the existing
    // selection must return ownership of the draft to the grid.
    if(i===activeTab && chartActive)activate(i);
    const extend=e.shiftKey, toggle=e.ctrlKey && p.row!==null && p.col!==null;
    if(!toggle && p.row!==null && p.col!==null && numericTab(tabs[i])){
      const inside=currentTab===tabs[i] && !extend && inSelection(p);
      dragSelection(e.currentTarget as HTMLTableCellElement,tabs[i],p,e.pointerId,inside);
      // Pressing a selected cell moves Qt's cursor before replacing its range.
      if(inside){
        moveCursor(p);
        return;
      }
    }
    if(toggle || i!==activeTab)e.preventDefault();
    if(i!==activeTab){
      activation ??= show(docs[tabs[i].id],tabs[i].index);
      const ok=await activation;
      activation=undefined;
      if(!ok || i!==activeTab)return;
    }
    if(toggle)togglePoint(p);
    else select(p,extend);
    if(e.defaultPrevented)void focusGrid();
  }

  async function switchTo(i:number,label:string,offset?:number){
    if(i!==activeTab && !await activate(i))return;
    selected=shown;
    await run(grid,offset===undefined?{kind:"edit",draft:{row:0,col:0,text:label}}:
      {kind:"flag",offset,on:!grid.flags![offset].on},"Applied");
  }

  let linkedCameras=$state(false);
  const surfaces=$derived(charts.filter(t=>t.kind==="3D"));
  function openChart(tab:Tab){
    if(tab.placement.mode==="maximized")tab.placement.mode="normal";
    if(linkedCameras && surfaces.length)tab.camera=surfaces[0].camera;
    tab.chart=true;
  }
  function cameraChange(tab:Tab,view:typeof home){
    tab.camera=view;
    if(linkedCameras)for(const other of surfaces)if(other!==tab)other.camera=view;
  }
  function graphSource(tab:Tab):ChartSource|undefined{
    const ref=tab.reference;
    if(ref?ref.issue:pairIssue)return;
    const other=ref??(tab===currentTab?compare:tab===peer?grid:undefined);
    if(other?.cells && other.cells.length===tab.view.y.length && other.cells[0].length===tab.view.x.length)
      return {cells:other.cells,name:other.name+(!ref && !sameAxes?" · by position":"")};
  }
  async function dragPoint(tab:Tab,p:Position,value:number){
    if(!editable)return;
    await raiseChart(tab,p);
    if(currentTab!==tab || !editable)return;
    await run(grid,{kind:"edit",draft:{...p,text:String(value)}},"Edited point");
  }
  async function raiseChart(tab:Tab,point?:Position) {
    if(tab!==currentTab || draft!==null){
      activation ??= show(docs[tab.id],tab.index,"chart");
      const ok=await activation;
      activation=undefined;
      if(!ok || tab!==currentTab)return false;
    }
    selected=shown;
    if(tab.placement.mode==="maximized")tab.placement.mode="normal";
    if(tab.chartPlace.mode==="minimized")tab.chartPlace.mode="normal";
    tab.chartLayer=++layer;
    if(point){
      select(point,false,false);
      void focusGrid();
    }
  }

  function originalLabel(doc:View,raw:boolean){
    const v=doc.cells[0][0];
    return raw?v.original_raw??v.raw:formatValue({...v,real:v.original_real,text:v.original},false,doc.step);
  }

  function display(v: Value) {
    return formatValue(v,raw && mode!=="Switch",grid?.step);
  }

  function axisTitle(doc:View,horizontal:boolean,rawMode:boolean){
    const name=horizontal?doc.x_label:doc.y_label;
    if(!rawMode || (horizontal?doc.x:doc.y)[0]?.raw==null)return name;
    const unit=horizontal?doc.x_unit:doc.y_unit;
    return (unit && name.endsWith(" ("+unit+")")?name.slice(0,-unit.length-3):name)+" (raw)";
  }

  function selectionText(format:CopyFormat="selection"){
    if(!selection)return "";
    return copyCells(grid,selection,format,display,raw);
  }

  function copyOptions(){
    return ([
      ["Copy displayed values","plain"],["Copy raw values","raw"],
      ["Copy with axes (scaled)","axes"],["Copy transposed","transpose"]
    ] as const).map(([name,format])=>({name,run:()=>writeClipboard(false,format),
      disabled:!editable||!selection||!grid||mode==="Switch"}));
  }

  function copy(e: ClipboardEvent) {
    if(draft!==null || !selection)return;
    e.preventDefault();
    e.clipboardData?.setData("text/plain",selectionText());
    status="Copied selection";
  }

  async function writeClipboard(whole:boolean,format:CopyFormat="selection"){
    if(!grid || !editable || mode==="Switch" || (!whole && !selection))return;
    try {
      const {id,revision,table}=grid;
      const text=whole?await invoke<string>("table_text",{id,revision,table}):selectionText(format);
      await navigator.clipboard.writeText(text);
      error="";status=whole?"Copied table · "+table:"Copied selection";
    } catch(e){error="Could not copy. "+String(e);}
    await focusGrid();
  }

  function pasteText(text:string){
    if(!editArea || !canEdit || !text.trim())return;
    selected=shown;
    void run(grid,{kind:raw?"rawpaste":"paste",row:editArea.top,col:editArea.left,text},"Pasted");
  }

  async function readClipboard(){
    const original=grid, where=editArea;
    try {
      const text=await navigator.clipboard.readText();
      if(grid===original && editArea===where)pasteText(text);
    } catch {error="Clipboard access unavailable. Select the cell and press Ctrl+V.";}
  }

  function clipboardItems(){
    return [
      {name:"Copy Selection",icon:"copy",key:"Ctrl+C",run:()=>writeClipboard(false),disabled:!editable || !selection || !grid || mode==="Switch"},
      {name:"Copy Table",icon:"copy-table",key:"Ctrl+Shift+C",run:()=>writeClipboard(true),disabled:!editable || !grid || mode==="Switch"},
      {name:"Paste",icon:"paste",key:"Ctrl+V",run:readClipboard,disabled:!canEdit}
    ];
  }

  function tableActions(){
    const locked=grid.tables[grid.active].locked;
    return [
      {name:"Undo",icon:"undo",key:"Ctrl+Z",run:undo,disabled:!grid.can_undo},
      {name:"Redo",icon:"redo",key:"Ctrl+Y",run:redo,disabled:!grid.can_redo},
      {name:"Revert table",separator:true,hint:"Restore values and clear table history",icon:"undo-all",key:"Ctrl+Shift+Z",run:revert,disabled:locked},
      {name:"Set Revert Point",hint:"Set current values as Original and clear table history",icon:"revert-flag",run:()=>run(grid,{kind:"checkpoint"},"Revert point set · table history cleared"),disabled:locked},
      ...clipboardItems().map((item,i)=>({...item,separator:i===0})),
      {name:"Interpolate",separator:true,icon:"interpolate",key:"Shift+I",run:()=>transform("interpolate",0),disabled:!canEdit || !selection || !!selection.cells || !numeric},
      {name:"Map Studio",icon:"map-studio",key:"Ctrl+Shift+M",run:()=>analysis=true,disabled:!numeric},
      {name:"MAF Scale",icon:"maf-scale",run:()=>{startMaf=true;analysis=true;},disabled:locked||grid.x.length*grid.y.length!==256},
      {name:"Import Table…",icon:"import-table",run:()=>importing={},disabled:locked||mode==="Switch"}
    ];
  }

  function comparisonHint(source:View){
    if(currentTab?.localMode)return "Local changes from revert point";
    if(!compare)return "Dimensions differ · "+source.y.length+" × "+source.x.length+" → "+grid.y.length+" × "+grid.x.length;
    if(pairIssue)return pairIssue+" · Inspect separately";
    if(!sameAxes)return "Different breakpoints · Comparing by position";
    return "Edits apply to the active BIN";
  }
  function localSummary(tab:Tab,compact=false){
    if(tab.delta?.changed)return compact?"Local Δ":"Local changes";
    if(tab.view.x.some(v=>v.change) || tab.view.y.some(v=>v.change))return "Local axis changes only";
    return "No local changes";
  }
  function setComparisonMode(next:string){
    if(!currentTab || !comparisonMode)return;
    if(currentTab.localMode)currentTab.localMode=next;
    else if(currentTab.reference)currentTab.tableMode=next;
    else compareMode=next;
  }
  function compareItems(){
    const tab=currentTab;
    const disabled=!tab||!numeric||!editable;
    function toggleLocal(){
      if(!tab)return;
      tab.localMode=tab.localMode?undefined:comparisonMode==="Percent" || comparisonMode==="Difference"?comparisonMode:"Values";
      void focusGrid(false);
    }
    return [
      {name:"Show Local Changes",hint:"Compare this table with its last revert point. Toggle again to return.",checked:!!tab?.localMode,disabled,run:toggleLocal},
      {name:"Compare To Table…",hint:"Overlay a table from this BIN or another open BIN",disabled,run:()=>choosing=true},
      ...["Values","Difference","Percent"].map(value=>({
        name:value==="Difference"?"Absolute":value,checked:comparisonMode===value,disabled:!editable||!comparisonMode,
        run:()=>{setComparisonMode(value);void focusGrid(false);}
      })),
      {name:"Clear overlay",hint:"Remove local and table overlays",disabled:disabled||!(tab?.localMode||tab?.reference),run:()=>{
        if(tab){tab.localMode=undefined;tab.reference=undefined;}
        void focusGrid(false);
      }}
    ];
  }

  function paletteItems(){
    return paletteNames.map(name=>({
      name:paletteLabel(name), checked:paletteName===name,
      run:()=>{paletteName=name; void focusGrid();}
    }));
  }

  async function dropdown(i:number,e:MouseEvent,items:typeof contextItems | typeof compareItems | typeof paletteItems){
    const box=(e.currentTarget as HTMLElement).getBoundingClientRect();
    if(!await activate(i))return;
    void popup.open(box.left,box.bottom,items());
  }

  async function openBits(i:number){
    if(!editable || !await activate(i) || i!==activeTab)return;
    if(grid.x.length===1 && grid.y.length===1)select({row:0,col:0});
    if(!value.editable || value.raw===null || grid.raw_signed==null)return;
    bitEditor=true;
  }
  async function saveBits(n:number){
    const ok=await run(grid,{kind:"edit",draft:{...pos,text:String(n),raw:true}},"Edited bits");
    return ok?"":error;
  }

  function contextItems(){
    const block=selection && (selection.top!==selection.bottom || selection.left!==selection.right);
    return [
      {name:"Edit value…",icon:"set-value",key:"F2",run:()=>begin(),disabled:!value?.editable},
      ...(grid.raw_signed!=null && pos.row!==null && pos.col!==null
        ? [{name:"Bits / Hex…",run:()=>openBits(activeTab),disabled:!value.editable || !!block}]
        : []),
      {name:"Edit selection…",icon:"adjust",run:()=>commands?.show("Edit"),disabled:!canEdit},
      revertSelectionItem(),
      ...tableActions(),
      ...copyOptions()
    ];
  }

  async function context(e:MouseEvent,i:number,p:Position){
    if(!editable)return;
    e.preventDefault();
    if(!await activate(i))return;
    if(inSelection(p))moveCursor(p);
    else select(p);
    void popup.open(e.clientX,e.clientY,contextItems());
  }

  function canRevertSelection(){
    if(!editable || !grid || mode==="Switch" || grid.tables[grid.active].locked)return false;
    if(!selection)return (!numeric || !!currentTab?.hasCursor) && value.editable && !!value.change;
    const {top,left,bottom,right,cells}=selection;
    if(cells)return cells.some(i=>grid.cells[Math.floor(i/grid.x.length)][i%grid.x.length].change);
    for(let r=top;r<=bottom;r++)for(let c=left;c<=right;c++)if(grid.cells[r][c].change)return true;
    return false;
  }
  function revertSelectionItem(){
    return {name:"Revert selection",hint:"Restore only the selection to Original in one undoable edit",
      disabled:!canRevertSelection(),run:()=>{
        selected=shown;
        void run(grid,{kind:"revert_selection",...pos,selection:selection??undefined},"Selection reverted");
      }};
  }

  function revert(){
    if(!grid || !editable || grid.tables[grid.active].locked)return;
    selected=shown;
    void run(grid,{kind:"revert"},"Reverted · table history cleared");
  }

  function flipFocus() {
    focus = !focus;
    void focusGrid();
  }

  function togglePoint(p:Position) {
    if(!selection || p.row===null || p.col===null || !editable)return select(p);
    const width=grid.x.length;
    const cells=new Set(sparse);
    if(!sparse) {
      for(let r=selection.top;r<=selection.bottom;r++)
        for(let c=selection.left;c<=selection.right;c++) cells.add(r*width+c);
    }
    const i=p.row*width+p.col;
    let next=p;
    if(!cells.delete(i))cells.add(i);
    else if(cells.size){
      // Typing targets the cursor. Keep it inside the remaining selection.
      const first=cells.values().next().value!;
      next=pos.row!==null && pos.col!==null && cells.has(pos.row*width+pos.col)
        ?pos:{row:Math.floor(first/width),col:first%width};
    }
    select(next);
    if(currentTab){
      if(cells.size)currentTab.sparse=cells;
      else currentTab.anchor=null;
    }
    void focusGrid();
  }

  function sourceDifference(v:Value,reference:Value){
    return raw && v.raw!==null && reference.raw!==null
      ? comparisonDetail(v.raw,reference.raw)
      : comparisonDetail(v.real,reference.real);
  }
  const sourceDelta=$derived(compare && !pairIssue && mode!=="Switch" && value
    ? sourceDifference(value,read(compare,pos)) : undefined);

  function moveCursor(next:Position) {
    if(!currentTab)return;
    if(selection)currentTab.rangeEnd??=pos;
    currentTab.hasCursor=true;
    selected=shown;
    pos=next;
  }

  function select(next: Position, extend = false, raise = true) {
    if (busy || !currentTab) return;
    if (draft !== null) {
      void focusGrid();
      return;
    }
    selected = shown;
    if(raise && chartActive && currentTab?.open)currentTab.layer=++layer;
    currentTab.hasCursor=true;
    currentTab.sparse=null;
    const start=currentTab.rangeEnd ? pos : anchor??pos;
    currentTab.rangeEnd=null;
    currentTab.anchor=extend && rectangle(start,next)?start:next;
    pos = next;
    error = "";
  }

  async function begin(initial?: string) {
    if (busy || draft !== null) return;
    selected = shown;
    if (!value.editable || mode === "Switch") {
      error = mode === "Switch" ? "Choose a named state." : "This value is fixed.";
      return;
    }
    // Qt edits the unrounded value, retaining the displayed format for hex.
    draftTouched = initial !== undefined;
    draft = initial ?? (isRaw || /^-?0x/i.test(value.text) ? display(value) : String(value.real));
    error = "";
    await focusGrid();
    if (initial === undefined) editor?.select();
  }

  function pendingEdit(text:string) {
    const area = pos.row!==null && pos.col!==null && selection && inSelection(pos) &&
      (selection.left !== selection.right || selection.top !== selection.bottom)
      ? selection : undefined;
    return { ...pos, text, raw:isRaw, selection:area };
  }

  function cancel() {
    if (busy) return;
    draft = null;
    error = "";
    status = "Edit canceled";
    void focusGrid();
  }

  async function run(doc: View, action: Action, message: string) {
    if (busy) return;
    saveAfterEdit = false;
    localEdit = ["edit","undo","redo","transform","flag","revert_selection"].includes(action.kind);
    if(!localEdit)activity=action.kind==="save"?"Saving "+(action.as_name||doc.name)+"…":
      action.kind==="reopen"?"Reloading "+doc.name+"…":"Updating "+doc.table+"…";
    busy = true;
    error = "";
    try {
      const peers=panels.filter(t=>t.id===doc.id && t.index!==doc.active).map(t=>t.index);
      const applied=await apply(doc, action, peers);
      // Return focus while the draft is still attached, before replacing the cell text.
      if(action.kind==="edit" && editor===document.activeElement)editor?.parentElement?.focus({preventScroll:true});
      update(applied);
      if(action.kind==="save")changed=changed.filter(id=>id!==doc.id);
      if(action.kind==="reopen"){corrected.maf[doc.id]?.clear();corrected.injector[doc.id]?.clear();}
      if(currentTab && ["checkpoint","revert","revert_selection","reopen"].includes(action.kind))currentTab.pasted=undefined;
      if(doc.id===shown)draft = null;
      // A fast Ctrl+S must use the just-applied revision of this same document.
      if (saveAfterEdit && ["edit", "flag", "paste", "rawpaste", "undo", "redo","transform","revert_selection"].includes(action.kind)) {
        localEdit=false;
        if(doc.external){
          busy=false;
          await save();
          return !error;
        }
        activity="Saving "+doc.name+"…";
        update(await apply(docs[doc.id], { kind: "save", draft: null }));
        message = "Saved";
      }
      status = message + " · " + (applied.report ? editSummary(applied.report)+" · " : "") + docs[doc.id].name;
      return true;
    } catch (e) {
      error = String(e);
      if(action.kind==="save" && doc.external && error.includes("changed on disk") && !changed.includes(doc.id))changed=[...changed,doc.id];
      return false;
    } finally {
      saveAfterEdit = false;
      localEdit = false;
      busy = false;
      if (!analysis && !pinned && doc.id === shown && (!error || draft !== null)) await focusGrid();
    }
  }

  async function openImage(startup=false,drop=false) {
    if(!editable)return;
    activity="Opening ROM…";
    busy=true;error="";
    try {await definitions.open(startup,drop);}
    finally {busy=false;}
  }

  function opened(doc:View){
    const existing=!!docs[doc.id];
    update(doc);
    selected=doc.id;
    status=(existing?"Already open · Kept current edits · ":"Opened · ")+doc.name;
    closed=closed.filter(path=>path!==doc.path);
    if(doc.external)void rememberFile(doc.id);
  }

  async function loadRom(xmlid:string,frame:string,withReference:boolean) {
    if (!editable) return;
    activity="Opening ROM…";
    busy=true; error="";
    let doc:View|null = null;
    try {
      doc=await invoke<View|null>("load_rom",{xmlid:xmlid.trim()||null,frame:frame?Number(frame):null,withReference});
      if(doc)opened(doc);
    } catch(e){ error=String(e); } finally { busy=false; }

  }

  function review(){
    if(editable && donor)importing={source:{id:donor.id,active:donor.active},mode:importMode};
  }

  async function transform(operation:Operation,amount:number|string,end?:number) {
    if (!editable || !editArea) return "Select editable cells first.";
    selected=shown;
    if(operation==="set"){
      await run(grid,{kind:"edit",draft:{...pos,text:String(amount),raw,selection:editArea}},"Applied");
      return error;
    }
    if(typeof amount!=="number" || !Number.isFinite(amount)){error="Enter a valid amount.";return error;}
    await run(grid,{kind:"transform",selection:editArea,operation,amount,raw,end},"Applied");
    return error;
  }

  function commitDraft() {
    if(draft===null)return true;
    if(draftTouched)return run(grid,{kind:"edit",draft:pendingEdit(draft)},"Applied");
    if(editor===document.activeElement)editor?.parentElement?.focus({preventScroll:true});
    draft=null;
    return true;
  }

  async function saveAs(){
    if(target?.read_only)return;
    if(target?.external)return save(undefined,true);
    if(selected===shown && draft!==null && !await commitDraft())return;
    if(target && !target.reference)dialog.showModal();
  }
  async function save(as_name?: string, choose=false,copy=false,batch=false) {
    if(!target || target.reference)return;
    if(target.read_only){error="Read-only inspection · Saving is disabled for this checksum method.";return;}
    // A cancelled picker or failed write leaves the committed edit undoable.
    if(!batch && selected===shown && draft!==null && !await commitDraft())return;
    if(target.needs_reference && !await attachReference())return;
    if(choose) {
      if(busy) return;
      activity=(copy?"Saving a copy of ":"Saving ")+target.name+"…";
      busy=true; error="";
      try {
        const updated=await invoke<View|{copy_checksum:string}|null>("export_rom",{id:target.id,revision:target.revision,table:target.table,draft:null,copy});
        if(updated) {
          if("copy_checksum" in updated)status="Copy saved · "+updated.copy_checksum+" · original still open";
          else {
            update(updated);await rememberFile(updated.id);changed=changed.filter(id=>id!==updated.id);
            status="Saved · "+updated.name;
          }
          return true;
        }
        else status="Save canceled";
      } catch(e) {error=String(e);} finally {busy=false; await focusGrid();}
      return;
    }
    return run(target, { kind: "save", draft: null, as_name }, "Saved");
  }

  async function saveStudio() {
    selected=shown;
    if(grid.reference)throw new Error("Reference comparison only. Saving is disabled.");
    const saved=await save();
    if(error)throw new Error(error);
    return !!saved;
  }

  function undo() {
    if (!busy && draft === null && grid?.can_undo) {
      selected = shown;
      return run(grid, { kind: "undo" }, "Undone");
    }
  }
  function redo() {
    if(editable && grid?.can_redo){
      selected=shown;
      return run(grid,{kind:"redo"},"Redone");
    }
  }

  function paste(e: ClipboardEvent) {
    if (draft !== null || pos.row === null || pos.col === null) return;
    e.preventDefault();
    pasteText(e.clipboardData?.getData("text/plain") ?? "");
  }

  function shortcut(e: KeyboardEvent) {
    if(e.isComposing)return;
    if (e.defaultPrevented || (!e.ctrlKey && e.key!=="Escape" && e.key!=="F1" && e.key!=="F5")) return;
    if (document.querySelector("dialog[open], [role=menu], "+openPopover)) return;
    if(e.ctrlKey && !e.altKey){
      const key=e.key.toLowerCase();
      // Native text Undo, Redo and clipboard actions belong to the focused field.
      if(e.target instanceof HTMLInputElement && e.target.type!=="checkbox" || e.target instanceof HTMLTextAreaElement){
        if(key==="z" || key==="y" || key==="c" || key==="m")return;
      }
      if(key==="w" || key==="q" || key==="l"){
        e.preventDefault();
        if(key==="w")requestCloseRom();
        if(key==="q")requestClose();
        if(key==="l")toolbar("Logger");
        return;
      }
      if(e.shiftKey && (key==="c" || key==="m")){
        e.preventDefault();
        if(editable && grid && mode!=="Switch"){
          if(key==="c")void writeClipboard(true);
          else if(numeric)analysis=true;
        }
        return;
      }
    }
    if (e.key==="F1" || (e.ctrlKey && ["p","o"].includes(e.key.toLowerCase()))) {
      e.preventDefault();
      if(editable && e.key.toLowerCase()==="o")void toolbar("Open");
      else if(editable)commands?.show(e.key==="F1"?"Keyboard Shortcuts":"Commands");
      return;
    }
    if(e.ctrlKey && currentTab && numeric && !e.altKey && ["=","+","-","0"].includes(e.key)){
      e.preventDefault();
      zoomGrid(currentTab,e.key==="0"?0:e.key==="-"?-10:10);
      return;
    }
    if (e.key==="Escape" && narrow && (peek||inspect)){peek=false;inspect=false;return;}
    if (e.key === "Escape" && draft === null && focus) { flipFocus(); return; }
    if (e.ctrlKey && e.key.toLowerCase() === "k") {
      e.preventDefault();
      goToTable();
      return;
    }
    if (e.ctrlKey && e.altKey && ["1","2","3"].includes(e.key)) {
      e.preventDefault();
      if(e.key==="1")toggleFreeform();
      if(e.key==="2" && canPair)toggleCompare();
      if(e.key==="3")flipFocus();
      return;
    }
    if (e.ctrlKey && (e.key === "Tab" || e.key === "F4")) {
      e.preventDefault();
      if (e.key === "F4") closeActive();
      else cycle(e.shiftKey ? -1 : 1);
      return;
    }
    if (e.key === "F5" || (e.ctrlKey && e.key.toLowerCase() === "r")) {
      e.preventDefault();
      requestReload();
      return;
    }
    if (!e.ctrlKey || e.altKey || !target || dialog.open) return;
    if (e.key.toLowerCase() === "s") {
      e.preventDefault();
      if (busy && !e.shiftKey && selected===shown) saveAfterEdit = true;
      else if (!busy) {
        if (e.shiftKey) saveAs();
        else void save();
      }
    } else if (e.key.toLowerCase() === "y" && draft === null) {
      e.preventDefault();
      void redo();
    } else if (e.key.toLowerCase()==="z" && e.shiftKey && editable) {
      e.preventDefault();
      revert();
    } else if (e.key.toLowerCase() === "z" && draft === null && !e.shiftKey) {
      e.preventDefault();
      undo();
    }
  }

  // Keys can arrive before Rust returns an edit. Apply them in order to the same
  // grid only after success. A rejected draft keeps its submitted text and focus.
  let following:KeyboardEvent[]|undefined;
  async function navigate(e: KeyboardEvent) {
    if(e.metaKey || e.isComposing)return;
    if(following){
      if(e.ctrlKey && !following.length && e.key.toLowerCase()==="s")return;
      if(/^(Arrow|Home|End)/.test(e.key) || (e.ctrlKey ? !e.shiftKey && ["s","z","y","a"].includes(e.key.toLowerCase())
          : e.key.length===1 || ["Enter","Escape","Tab","F2","PageUp","PageDown","Backspace","Delete"].includes(e.key))){
        e.preventDefault();
        following.push(e);
      }
      return;
    }
    if(busy)return;
    const tab=currentTab;
    const result=gridKey(e);
    if(!busy)return result;
    following=[];
    try{
      await result;
      for(const next of following){
        if(error || currentTab!==tab)break;
        await gridKey(next,true);
      }
    }finally{following=undefined;}
  }

  function adjacentCell(reverse:boolean){
    const width=grid.x.length, count=width*grid.y.length;
    const index=((pos.row??0)*width+(pos.col??0)+(reverse?-1:1)+count)%count;
    return {row:Math.floor(index/width),col:index%width};
  }

  // Once Tab has opened the next input, the browser can no longer perform
  // the default text operations of keydowns delivered to its predecessor.
  function inputKey(field:HTMLInputElement,e:KeyboardEvent){
    const key=e.key;
    if(e.ctrlKey && key.toLowerCase()==="a")return field.select();
    let start=field.selectionStart!,end=field.selectionEnd!;
    if(/^(Arrow|Home|End)/.test(key)){
      const back=field.selectionDirection==="backward";
      const anchor=back?end:start,caret=back?start:end;
      const left=key==="ArrowLeft" || key==="Home" || key==="ArrowUp";
      const edge=e.ctrlKey || (key!=="ArrowLeft" && key!=="ArrowRight");
      const next=edge ? (left?0:field.value.length) : start!==end && !e.shiftKey ? (left?start:end)
        : Math.max(0,Math.min(field.value.length,caret+(left?-1:1)));
      if(e.shiftKey)field.setSelectionRange(Math.min(anchor,next),Math.max(anchor,next),next<anchor?"backward":"forward");
      else field.setSelectionRange(next,next);
    }else if(!e.ctrlKey && (key.length===1 || key==="Backspace" || key==="Delete")){
      if(start===end && key==="Backspace")start=Math.max(0,start-1);
      if(start===end && key==="Delete")end++;
      field.setRangeText(key.length===1?key:"",start,end,"end");
      draftTouched=true;
      draft=field.value;
    }
  }

  async function gridKey(e:KeyboardEvent,replay=false) {
    if(e.ctrlKey && !e.shiftKey && !e.altKey){
      const key=e.key.toLowerCase();
      if(replay && key==="s")return save();
      if(draft===null && (key==="z" || key==="y")){
        e.preventDefault();
        if(key==="z")return undo();
        return redo();
      }
    }
    if (e.ctrlKey && !e.altKey && e.key==="a" && draft===null && numeric && currentTab) {
      e.preventDefault();
      if(pos.row===null || pos.col===null)pos={row:0,col:0};
      currentTab.anchor={row:0,col:0};
      currentTab.rangeEnd={row:grid.y.length-1,col:grid.x.length-1};
      currentTab.sparse=null;
      return focusGrid();
    }
    if(replay && editor && draft!==null && !["Escape","Enter","Tab"].includes(e.key))return inputKey(editor,e);
    if ((e.ctrlKey || e.altKey) && (draft!==null || !/^(Arrow|Home|End)/.test(e.key)))return;
    if (draft !== null) {
      if (e.key === "Escape" || e.key === "Enter" || e.key === "Tab") {
        e.preventDefault();
        if (busy) return;
        if (e.key === "Escape") return cancel();
        const ok = await commitDraft();
        if (ok && e.key === "Tab" && numeric) {
          select(adjacentCell(e.shiftKey));
          await begin();
        }
      }
      return;
    }
    if (busy) return;
    if(canEdit){
      if(e.key==="*"){e.preventDefault();return tools.multiply();}
      const step=stepKey(editSteps(grid,raw),e.key,e.shiftKey);
      if(step!==undefined){e.preventDefault();return transform("increment",step);}
    }
    if (e.shiftKey && e.key.toLowerCase()==="i" && numeric && canEdit && selection && !selection.cells) {
      e.preventDefault();
      return transform("interpolate",0);
    }
    if (e.key === "Enter" || e.key === "F2" || /^[0-9.,+-]$/.test(e.key)) {
      e.preventDefault();
      return begin(e.key.length === 1 ? e.key : undefined);
    }
    if (!numeric) return;
    if(e.key==="Escape" && !focus){
      // Tab moves within the table. Keep a keyboard route back to its controls.
      const controls=document.querySelectorAll<HTMLButtonElement>(".frame.active .verbs button:enabled");
      for(const button of controls)if(button.offsetWidth){button.focus();break;}
      return;
    }
    if(e.key==="Tab"){
      e.preventDefault();
      select(adjacentCell(e.shiftKey));
      return focusGrid();
    }
    let row = pos.row ?? -1;
    let col = pos.col ?? -1;
    switch (e.key) {
      case "ArrowDown": row++; break;
      case "ArrowUp": row--; break;
      case "ArrowLeft": col--; break;
      case "ArrowRight": col++; break;
      case "Home": col=0; if(e.ctrlKey)row=0; break;
      case "End": col=grid.x.length-1; if(e.ctrlKey)row=grid.y.length-1; break;
      default: return;
    }
    e.preventDefault();
    if(!e.altKey && pos.row!==null && pos.col!==null && (row<0 || col<0))return;
    if (row < -1 || col < -1 || (row < 0 && col < 0) ||
        row >= grid.y.length || col >= grid.x.length) return;
    const next={ row: row < 0 ? null : row, col: col < 0 ? null : col };
    if(e.ctrlKey && !e.altKey && row>=0 && col>=0)moveCursor(next);
    else select(next,e.shiftKey);
    await focusGrid();
  }

  function inSelection(p:Position) {
    if (!selection || p.row===null || p.col===null) return !!anchor && same(p);
    if(sparse)return sparse.has(p.row*grid.x.length+p.col);
    return p.row>=selection.top && p.row<=selection.bottom && p.col>=selection.left && p.col<=selection.right;
  }

  function same(p: Position) {
    return pos.row === p.row && pos.col === p.col;
  }
</script>

<svelte:window onkeydown={shortcut} />

{#snippet differenceControls()}
  {@const disabled=!editable || localChanges?.size===0}
  <div class="difference-nav" role="group" aria-label={localChanges?"Navigate local changes":"Navigate differences"}>
    <button disabled={disabled} aria-label="Previous difference" title={localChanges?"Previous local change":"Previous difference"} onclick={()=>nextDifference(-1)}>
      <svg aria-hidden="true" width="14" height="14" viewBox="0 0 16 16">
        <path d="m10 4-4 4 4 4" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>
      </svg>
    </button>
    {#if localChanges}
      <output aria-label="Local changes" style:min-width={3+2*String(localChanges.size).length+"ch"}
        title={changeRank?"Local change "+changeRank+" of "+localChanges.size:localSummary(currentTab!)}>
        {localChanges.size?(changeRank??"–")+" / "+localChanges.size:"None"}
      </output>
    {/if}
    <button disabled={disabled} aria-label="Next difference" title={localChanges?"Next local change":"Next difference"} onclick={()=>nextDifference(1)}>
      <svg aria-hidden="true" width="14" height="14" viewBox="0 0 16 16">
        <path d="m6 4 4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>
      </svg>
    </button>
  </div>
{/snippet}

{#snippet point(p:Position,i:number,v:Value,min:number,max:number,paint=true,axisLabel?:string)}
  {@const tab=tabs[i]}
  {@const current=i===activeTab}
  {@const axis=p.row===null || p.col===null}
  {@const rawCell=(current?raw:tab.raw) && v.raw!==null}
  {@const caption=axisLabel ?? formatValue(v,rawCell,axis?0:tab.step)}
  {@const diff=axis?undefined:tab.delta?.cells[p.row!][p.col!]}
  {@const source=axis && current && compare && !pairIssue && !tab.localMode && !sameAxes?read(compare,p):undefined}
  {@const detail=source?"Current "+caption+" · Source "+formatValue(source,rawCell)+" · Δ "+sourceDifference(v,source):diff?.title}
  {@const readout=tab.displayMode==="Source" && compare && !axis?formatValue(read(compare,p),rawCell,compare.step)
    :tab.displayMode==="Difference" || tab.displayMode==="Percent"?diff?.label:undefined}
  {@const border=!axis && tab.pasted?.get(p.row!*tab.view.x.length+p.col!)}
  {@const id=p.row===null?"x-"+p.col:p.col===null?"y-"+p.row:"cell-"+p.row+"-"+p.col}
  {@const label=axis?axisTitle(tab.view,p.row===null,rawCell):tab.label}
  <svelte:element this={axis?"th":"td"} role={p.row===null?"columnheader":p.col===null?"rowheader":"gridcell"}
    data-testid={current?id:undefined} tabindex={current && same(p)?0:-1} aria-selected={current && inSelection(p)}
    aria-current={current && tab.hasCursor && same(p) ? "true" : undefined}
    aria-label={label + " " + (detail || (rawCell?"raw ":"")+caption) + (v.change ? ", raw "+v.change+" from original" : "")}
    data-direction={tab.displayMode==="Values"?diff?.direction:undefined}
    class:linked={!current && linkSelection && peer===tab && currentTab?.hasCursor && inSelection(p)}
    class:crosshair={axis && (current || linkSelection&&peer===tab) && currentTab?.hasCursor && (p.row===null ? pos.col===p.col : pos.row===p.row)}
    class:tracked={current && axis && (p.row===null ? overlay[1]?.nearest===p.col : overlay[2]?.nearest===p.row)}
    class:changed={!!v.change} data-change={v.change} aria-readonly={!v.editable}
    title={detail??(axis?rawCell?formatValue(v,false):caption:(v.real+" "+tab.unit).trim()+(v.raw!==null?" · raw "+v.raw:""))}
    style={axis || !colors || !paint ? "" : diff?.style || heat((current?raw:tab.raw)?v.raw??v.real:v.real,min,max,paletteName)}
    onpointerdown={e=>pick(i,p,e)} oncontextmenu={e=>context(e,i,p)}
    onfocus={()=>{if(current){tab.hasCursor=true;if(!same(p))select(p);}}}
    ondblclick={()=>editPoint(i,p)}>
    {#if readout && !(current && same(p) && draft!==null)}
      <small class="comparison-value">{paint?compactComparison(readout,tab.gridSize.characters[p.col!]):readout}</small>
    {:else}
      {caption}
    {/if}
    {#if current && same(p) && draft!==null}
      <input bind:this={editor} type="text" aria-label={label} aria-invalid={!!error}
        value={draft} readonly={working} spellcheck={false} autocomplete="off"
        oninput={e => {
          // Preserve the submitted text without repainting the caret as read-only on every Enter.
          if (busy) { e.currentTarget.value = draft ?? ""; return; }
          draftTouched = true;
          draft = e.currentTarget.value;
          error = "";
        }} />
    {:else}
      {#if border}<span aria-hidden="true" class="paste-outline" style:border-style={border}></span>{/if}
    {/if}
  </svelte:element>
{/snippet}

{#snippet documentTab(tab:Tab,i:number,chart:boolean)}
  {@const entry=tab.view.tables[tab.index]}
  {@const name=entry.name+(chart?(entry.kind==="3D"?" (3D)":" (Curve)"):"")}
  <div class:active={tab===currentTab && chart===chartActive}>
    <button aria-current={tab===currentTab && chart===chartActive?"true":undefined} aria-label={name+" — "+tab.view.name} title={name+" — "+(tab.view.path||tab.view.name)} onclick={()=>chart?raiseChart(tab):activate(i)}>
      <i style:--icon={"url('/icons/"+(chart?(entry.kind==="3D"?"cube":"curve"):icons[entry.kind])+".svg')"}></i>
      <DocumentTitle text={name+" — "+tab.view.name} {scale}/>
      {#if tab.view.dirty_tables.includes(tab.index)}<span aria-label="Unsaved">●</span>{/if}
    </button>
    <button aria-label={"Close "+name} disabled={!editable} onclick={()=>{if(chart)closeChart(tab);else closeTab(i);}}>×</button>
  </div>
{/snippet}

<div class="app editor" class:compact class:light>
  <span class="font-probe" bind:clientWidth={em}></span>
  <MenuBar menus={menu} {updateAvailable} showUpdate={()=>updates.open()}/>
  <Updates bind:this={updates} notice={value=>updateAvailable=value}
    idle={ready && editable && !analysis && !checkingClose && !managingMaf && !pinned}
    install={requestInstall}/>
  <Definitions bind:this={definitions} bind:hasLibrary {opened} failed={msg=>error=msg}/>
  {#if managingMaf}
    <MafTransfers bind:this={transfersDialog} {paletteName} onClose={()=>managingMaf=false}
      onSave={()=>{managingMaf=false;status="MAF transfer functions updated";}}/>
  {/if}
  <TableJump bind:this={jump} {docs} {level} {show}/>
  <GridMenu bind:this={popup} back={focusGrid}/>
  <Commands bind:this={commands} showUpdates={()=>updates.open(true)} {canEdit} {grid} {mode} {loadRom} {transform} selection={editArea} {raw}
    {appearance} {compact} {fontSize} palette={paletteName} {uiSize} {menu} {layout} {showDetails} {level} {colors}
    chart={!!active?.chart} arrange={setLayout}
    saveAppearance={async next=>{
      const changed=layout!==next.layout;
      await savePreferences({...preferences(),...next,layoutRatios:changed?{}:layoutRatios,viridis:next.palette==="Viridis"});
      ({appearance,compact,fontSize,palette:paletteName,uiSize,showDetails,level,colors}=next);
      if(changed)setLayout(next.layout);
    }}/>
  {#if gallery}
    <LayoutGallery active={effective} count={windows.length} canGraph={numeric} previous={!!previous}
      choose={setLayout} restore={restorePrevious} save={saveLayout} load={loadLayout} rom={target?.name??""}
      bind:layouts bind:favorites={favoriteLayouts} close={()=>gallery=false}/>
  {/if}
  <Toolbars layout={effective} returnLayout={beforeFreeform?.layout??"Automatic"} bind:this={tools} {grid} {target} {editable} busy={working} {focus} {compared} short={dockWidth<845*scale} {canPair} {canEdit}
    bind:raw bind:colors {surface} command={toolbar} {transform} choosePartner={editable && active && windows.length>1?choosePartner:undefined}/>
  <main class:focus class:details={!!panels.length && (narrow?inspect:showDetails)} class:treeHidden={!docs.length || !showTree && !narrow} class:narrow class:peek aria-busy={busy} data-ready={ready}
    bind:clientWidth={dockWidth} bind:clientHeight={dockHeight}
    style:--left={dock[0]+"px"} style:--right={dock[1]+"px"}>
    <RomTree bind:this={tree} bind:favorites pin={scalarPins.length&&editable?()=>pinned=true:undefined} {docs} {shown} {selected} bind:level disabled={working} {show}
      choose={id=>{if(editable){selected=id; error=""; status="Selected "+docs[id].name;}}}/>
    <div role="presentation" class="splitter left" onpointerdown={e=>resizeDock(e,"left")}></div>
    <section class="workspace" aria-label="Table editor">
      <div class="navigator" class:empty={!docs.length}>
        {#if narrow && !focus}<button aria-pressed={peek} onclick={()=>{peek=!peek;inspect=false;}}>ROMs</button>{/if}
        <div class="tabs">
          {#each tabs as tab,i (tab)}{@render documentTab(tab,i,false)}{/each}
          {#each charts as tab (tab)}{@render documentTab(tab,tabs.indexOf(tab),true)}{/each}
        </div>
        {#if narrow && !focus}<button aria-pressed={inspect} onclick={toggleInspector}>Inspector</button>{/if}
        {#if panels.length}<button onclick={restoreActive} title="Restore active window">Restore</button>{/if}
      </div>
        {#if target && changed.includes(target.id)}
          <div role="alert" class="disk-notice">
            <span title={target.path}>{target.name} changed on disk</span>
            <button disabled={busy} aria-label="Reload changed ROM" onclick={requestReload}>Reload</button>
            <button disabled={busy} onclick={()=>save(undefined,true,true)}>Save copy…</button>
          </div>
        {/if}
        {#if donor}
          <div class="comparison">
            <span class="badge" title={grid.path||grid.name}>Active · {elideMiddle(grid.name,160*scale,scale)}</span>
            <label>Source <select title={donor.path||donor.name} disabled={!editable} value={donor.id} onchange={e=>chooseDonor(Number(e.currentTarget.value))}>
              {#each sources as source}<option value={source.id} title={source.path||source.name}>{elideMiddle(source.name,160*scale,scale)}</option>{/each}
            </select></label>
            {#if comparisonMode}
              <label><span>{currentTab?.localMode?localSummary(currentTab,true):"Show"}</span> <select aria-label="Comparison value" value={comparisonMode} onchange={e=>setComparisonMode(e.currentTarget.value)}>
                <option>Values</option>
                {#if !currentTab?.localMode}<option>Source</option>{/if}
                <option value="Difference">Absolute</option><option>Percent</option>
              </select></label>
            {/if}
            <label>Import <select disabled={!editable} bind:value={importMode}>
              <option value="exact">Matching axes</option>
              <option value="axes">Copy axes and pad edges</option>
              <option value="resample">Resample to current axes</option>
            </select></label>
            {#if numeric && (compare || localChanges)}
              {@render differenceControls()}
            {/if}
            {#if peer}
              <button disabled={!editable} onclick={reversePair} title="Make the other ROM the destination" aria-label="Reverse pair">⇄</button>
              {#if numeric}
                <label><input type="checkbox" bind:checked={linkSelection}/>Link selection</label>
                <label><input type="checkbox" bind:checked={linkScale}/>Shared scale</label>
              {/if}
            {/if}
            {#if mode!=="Switch"}<button disabled={!editable} onclick={review}>Review import…</button>{/if}
            <small>{comparisonHint(donor)}</small>
          </div>
        {/if}

      <div class="canvas" class:tiled={automatic && visible.length>1} bind:this={board} data-testid="window-board" bind:clientWidth={width} bind:clientHeight={height}>
        {#if !docs.length && ready}
          <Welcome {recent} open={()=>openImage()} manage={()=>definitions.show()} logger={()=>toolbar("Logger")}
            library={hasLibrary} pick={openRecent} disabled={!editable}/>
        {:else if target && !panels.length}
          <div class="no-table"><h1>{target.name}</h1><p>{target.definition} · {target.tables.filter(t=>!t.hidden).length} parameters</p>
            <button onclick={goToTable}>Find parameter… <kbd>Ctrl+K</kbd></button></div>
        {/if}
        {#each tabs as tab,i (tab)}
          {@const doc=tab.view}
          {@const entry=doc.tables[tab.index]}
          {@const current=i===activeTab}
          {@const size=tab.size}
          {@const slot=tabs.slice(0,i).filter(t=>numericTab(t)===size.numeric).length}
          {@const start=placement(tab.placement)??studio(width,height,scale,size,slot,tab.titleHeight)}
          {@const dirty=doc.dirty_tables.includes(tab.index)}
          {@const title=doc.table+" — "+doc.name}
          <WindowFrame pane={key(tab)} swap={automatic?swap:undefined} initial={start} override={paneBounds(tab)} expanded={focus && current} restore={flipFocus} {width} {height} {scale} {title} {dirty} active={current && !chartActive}
            bind:place={tab.placement} layer={tab.layer} icon={icons[entry.kind]}
            slot={tabs.slice(0,i).filter(t=>t.placement.mode==="minimized").length}
            testid={"window-"+tab.id+"-"+tab.index} raise={()=>activate(i)} minimize={()=>minimize(i)} close={()=>closeTab(i)}>
            <div class="metadata" bind:clientHeight={tab.titleHeight}
              style:margin-bottom={sharedGrid && (current || tab===peer) ? Math.max(currentTab!.titleHeight,peer!.titleHeight)-tab.titleHeight+"px" : undefined}>
              <TableHeader view={doc}/>
            </div>
            {#if size.numeric}
              <div class="verbs">
                {#if current}
                  <div class="verb-icons">
                    {#each tableActions() as action,n}
                      {#if n===2 || n===4 || n===7}<i class="divider"></i>{/if}
                      <button title={action.name+(action.key?" ("+action.key+")":"")+("hint" in action && action.hint?" · "+action.hint:"")} aria-label={"Table · "+action.name}
                        class:history-reset={n===2 || n===3} disabled={!editable || action.disabled} onclick={action.run}>
                        <i style:--icon={"url('/icons/"+action.icon+".svg')"}></i><span>{action.name}</span>
                      </button>
                    {/each}
                    <i class="divider"></i>
                  </div>
                {/if}
                <button class="edit-menu" aria-label="Edit…" aria-haspopup="menu" disabled={!editable} onclick={e=>dropdown(i,e,contextItems)}>Edit ▾</button>
                <button class="compare-menu" aria-label="Compare ▾" title="Compare table" aria-haspopup="menu" disabled={!editable} onclick={e=>dropdown(i,e,compareItems)}>
                  <span>Compare ▾</span><i style="--icon:url(/icons/compare.svg)"></i>
                </button>
                {#if current && localChanges && !donor}
                  {@render differenceControls()}
                {/if}
                {#if entry.kind==="2D"}<button onclick={async()=>{if(await activate(i))toolbar("Surface");}}>Curve</button>{/if}
                <div class="grid-zoom" role="group" aria-label="Grid zoom">
                  <button aria-label="Zoom grid out" title="Zoom out · Ctrl+−" onclick={()=>zoomGrid(tab,-10)} disabled={tab.gridSize.zoom<=tab.gridSize.minimum}>−</button>
                  <button aria-label="Reset grid zoom" title="Reset to 100% · Ctrl+0" onclick={()=>zoomGrid(tab,0)}>{tab.gridSize.zoom}%</button>
                  <button aria-label="Zoom grid in" title="Zoom in · Ctrl++" onclick={()=>zoomGrid(tab,10)} disabled={tab.gridSize.zoom>=220}>+</button>
                  <button aria-label="Fit" title={tab.gridSize.limited?"Minimum readable size reached. Scroll to see more cells."+(focus?"":" Use Focus (Ctrl+Alt+3) for more room."):"Fit table to window as it resizes"} aria-pressed={tab.zoom===undefined} onclick={()=>zoomGrid(tab,"fit")}>{tab.gridSize.limited?"Fit · scroll":"Fit"}</button>
                </div>
              </div>
            {/if}

            <div class="data" class:single={!size.numeric}>
              {#if entry.kind==="Switch"}
                <SwitchEditor {doc} {busy} bind:focus={tab.flagBit} bind:contentHeight={tab.switchHeight} choose={(name,n)=>switchTo(i,name,n)}/>
              {:else if size.numeric}
                {@const common=sharedRange && (current||tab===peer)?sharedRange:undefined}
                {@const {min,max,minLabel,maxLabel}=common??size}
                {@const {columns,side}=tab.gridSize}
                {@const delta=tab.delta?.issue?undefined:tab.delta}
                {@const counts=current?raw:tab.raw}
                {@const xTitle=axisTitle(doc,true,counts)}
                {@const yTitle=axisTitle(doc,false,counts)}
                {@const range=counts?doc.raw_range+" raw":doc.range+" "+doc.unit}
                <div class="axis top" title={xTitle+" · "+range}>
                  <span>{xTitle}</span>
                  <small class:reference={!!tab.delta} title={tab.delta?.name}>{tab.delta?.issue || (delta?
                    (tab.localMode?localSummary(tab):tab.reference?delta.name:"Δ vs source")+" · "+(tab.displayMode==="Difference"?"Absolute":tab.displayMode)
                    :"range "+range)}</small>
                </div>
                <div class="map">
                  {#if entry.kind==="3D"}
                    <div class="axis vertical" title={yTitle} style:--head={size.head+"px"}
                      style:--rows={doc.cells.length*tab.gridSize.row+"px"}>{yTitle}</div>
                  {/if}
                  <div class="scroll" bind:this={tab.scroll} use:protectGridEdges={columns} onscroll={()=>gridScrolled(tab)} onwheel={e=>{if(e.ctrlKey){e.preventDefault();zoomGrid(tab,e.deltaY<0?10:-10);}}}
                    bind:offsetWidth={tab.gridWidth} bind:offsetHeight={tab.gridHeight}
                    bind:clientWidth={tab.clientWidth} bind:clientHeight={tab.clientHeight}
                    style:--pad={tab.gridSize.padding+"px"} style:--font={tab.gridSize.font+"px"} style:--row={tab.gridSize.row+"px"} style:--head={size.head+"px"} style:--side={side+"px"}>
                    <table role="grid" aria-label={doc.table+" ("+(counts?"raw":doc.unit)+")"}
                      style:width={columns.reduce((a,b)=>a+b,side)+"px"}
                      onkeydown={navigate} onpaste={paste} oncopy={copy}>
                      <colgroup>
                        <col style:width={side+"px"}/>
                        {#each columns as col}<col style:width={col+"px"}/>{/each}
                      </colgroup>
                      <thead><tr><th scope="col"></th>
                        {#each doc.x as value,col}{@render point({row:null,col},i,value,min,max,true,size.xLabels[col])}{/each}
                      </tr></thead>
                      <tbody>
                        {#each doc.cells as cells,row}
                          <tr>
                            {@render point({row,col:null},i,doc.y[row],min,max,true,size.yLabels[row])}
                            {#each cells as value,col}{@render point({row,col},i,value,min,max)}{/each}
                          </tr>
                        {/each}
                      </tbody>
                    </table>
                  </div>
                </div>
                {#if doc.x.length===1 && doc.y.length===1 && doc.raw_signed!=null && !delta}
                  <div class="single-value">
                    <button disabled={!editable || !doc.cells[0][0].editable} onclick={()=>openBits(i)}>Bits / Hex…</button>
                    <span>Original {originalLabel(doc,current?raw:tab.raw)} {(current?raw:tab.raw)?"Raw":doc.unit}</span>
                  </div>
                {:else}
                  <div class="legend">
                    {delta?-Number(delta.extent.toPrecision(5)):minLabel}<span style:background={colors?"linear-gradient(to right,"+(delta?.stops??(palettes[paletteName])).join(",")+")":"var(--line)"}></span>
                    {delta?Number(delta.extent.toPrecision(5)):maxLabel}
                    {#if delta&&tab.displayMode==="Percent"}<div>%</div>
                    {:else if !(current?raw:tab.raw) && doc.unit}<div class="unit" title={doc.unit}>{doc.unit}</div>{/if}
                    {#if current && selection}
                      {@const rows=selection.bottom-selection.top+1}
                      {@const cols=selection.right-selection.left+1}
                      <small>Selected {cols}×{rows} ({sparse?.size??rows*cols})</small>
                    {/if}
                    <button aria-label="Heatmap palette" aria-haspopup="menu" title="Heatmap palette"
                      disabled={!editable} onclick={e=>dropdown(i,e,paletteItems)}>▾</button>
                  </div>
                {/if}
              {:else}
                <div class="scalar">
                  <table role="grid" aria-label={doc.table} onkeydown={navigate} onpaste={paste} oncopy={copy}>
                    <tbody><tr>{@render point({row:0,col:0},i,doc.cells[0][0],0,0,false)}</tr></tbody>
                  </table>
                  <span>{(current?raw:tab.raw)?"Raw":doc.unit}</span>
                  <small>Original {originalLabel(doc,current?raw:tab.raw)}</small>
                  <div>
                    {#if doc.raw_signed!=null}
                      <button disabled={!editable || !doc.cells[0][0].editable} onclick={()=>openBits(i)}>Bits / Hex…</button>
                    {/if}
                  </div>
                </div>
              {/if}
            </div>
          </WindowFrame>
        {/each}
        {#each charts as tab,offset (tab)}
          {@const doc=tab.view}
          {@const entry=doc.tables[tab.index]}
          {@const current=tab===currentTab}
          {@const chartWidth=Math.min(width,Math.round(540*scale))}
          {@const initial=placement(tab.chartPlace)??{
            x:width-chartWidth-Math.round((12+26*offset)*scale),y:Math.round((42+30*offset)*scale),
            width:chartWidth,height:Math.min(height,Math.round(400*scale))}}
          {@const position=current||linkSelection&&peer===tab?pos:tab.point}
          {@const onselect=(p:Position)=>raiseChart(tab,p)}
          {@const onedit=entry.locked?undefined:(p:Position,v:number)=>dragPoint(tab,p,v)}
          {@const source=graphSource(tab)}
          <WindowFrame pane={key(tab,true)} swap={automatic?swap:undefined} {initial} {width} {height} {scale} override={paneBounds(tab,true)} expanded={focus && current && chartActive} restore={flipFocus}
            dirty={doc.dirty_tables.includes(tab.index)} title={doc.table+(entry.kind==="3D"?" (3D)":" (Curve)")+" — "+doc.name}
            active={current && chartActive} bind:place={tab.chartPlace} layer={tab.chartLayer} chart icon={entry.kind==="3D"?"cube":"curve"}
            slot={tabs.filter(t=>t.placement.mode==="minimized").length+charts.slice(0,offset).filter(t=>t.chartPlace.mode==="minimized").length}
            testid={current?"chart-window":"chart-window-"+tab.id+"-"+tab.index}
            raise={()=>raiseChart(tab)} minimize={()=>closeChart(tab,true)} close={()=>closeChart(tab)}>
            {#if entry.kind==="3D"}
              <Surface view={doc} {position} {onselect} {paletteName} {onedit} {source} cameras={surfaces.length>1}
                bind:linked={linkedCameras} bind:nav={()=>tab.camera,v=>cameraChange(tab,v)}/>
            {:else}
              <Curve view={doc} {position} {onselect} {onedit} {source}/>
            {/if}
          </WindowFrame>
        {/each}
        {#if automatic && !maximized}
          {#each arrangedBoard.dividers as d (d.key)}
            <button class="layout-divider" class:horizontal={d.axis==="y"}
              aria-label={d.axis==="x"?"Resize columns":"Resize rows"}
              title="Drag to resize · Double-click to reset"
              style:left={d.x+"px"} style:top={d.y+"px"} style:width={d.width+"px"} style:height={d.height+"px"}
              style:z-index={layer+1} onpointerdown={e=>split(d,e)}
              onkeydown={e=>{if(e.key.startsWith("Arrow")){e.preventDefault();layoutRatios={...layoutRatios,[d.key]:d.fraction+(['ArrowLeft','ArrowUp'].includes(e.key)?-.025:.025)};}}}
              onclick={e=>{if(e.detail===0 || e.detail===2){const clean={...layoutRatios};delete clean[d.key];layoutRatios=clean;}}}></button>
          {/each}
        {/if}
      </div>
    </section>
    <div role="presentation" class="splitter right" onpointerdown={e=>resizeDock(e,"right")}></div>
    <Inspector flagBit={currentTab?.flagBit} detailText={(currentTab?.localMode || currentTab?.reference) && pos.row!==null && pos.col!==null?currentTab.delta?.cells[pos.row]?.[pos.col]?.title:undefined} {grid} {pos} {selection} {raw} openTable={n=>show(grid,n)} {compare} {sourceDelta} {overlay} metadataOnly={numeric && !currentTab?.hasCursor} editing={draft!==null} busy={working} {cancel}/>
  </main>
  {#if bitEditor && grid && value.raw!==null && grid.raw_signed!=null}
    <BitEditor bind:this={bitsDialog} name={grid.table} raw={value.raw} width={value.width} signed={grid.raw_signed}
      save={saveBits} close={()=>{bitEditor=false;void focusGrid();}}/>
  {/if}
  {#if pinned && target}
    <PinnedScalars bind:this={pinSheet} doc={target} indices={scalarPins} commit={commitScalar} close={()=>pinned=false}
       open={index=>{pinned=false;void show(target,index);}}/>
  {/if}
  {#if correction}
    <CorrectionReview view={grid} request={correction} previousRevision={corrected[correction.kind][grid.id]?.get(grid.active)}
      applied={next=>{
        const targets=corrected[correction!.kind];
        (targets[next.id]??=new Map()).set(next.active,next.revision);
        update(next); status="Correction applied · "+next.table;error="";
      }}
      done={()=>{correction=undefined;void focusGrid();}}/>
  {/if}
  {#if analysis}
    <Analysis bind:this={studioDialog} view={grid} initialPoint={currentTab?.hasCursor?pos:undefined}
      {startMaf} {paletteName} {colors} {light} {fontSize} {compact} onOpenMode={index=>show(grid,index)} onSave={saveStudio}
      onApplied={doc=>{update(doc); selected=shown; status="Applied · "+doc.table; error="";}}
      onClose={exit=>{analysis=false;startMaf=false;if(exit)void requestClose();else void focusGrid();}}/>
  {/if}
<footer>
  <span role="status" class:failed={error} class="copyable" title={feedback}>{feedback}</span>
  {#if target}
    <span class="badge layout">{focus?"Focus":compared?donor?"Paired tables":"Paired · Layout only":layoutLabel(layout)}</span>
    {#each chips as region}
      {@const hidden=target.regions.length-chips.length}
      <button class="badge checksum" onclick={showProperties} data-state={region.status} title={hidden?target.regions.map(regionText).join("\n"):region.detail}
        aria-label={region.name+" "+region.status+" "+region.detail}>{regionText(region)}{hidden?" +"+hidden:""}</button>
    {:else}
      {#if target.checksum}<span class="badge checksum" title={target.checksum}>{target.checksum}</span>{/if}
    {/each}
    <button class="badge" title={[target.definition_method,target.definition_path,target.definition,target.path||target.name,target.checksum].filter(Boolean).join("\n")}
      aria-label={(definitionName||target.name)+(target.dirty?" · Unsaved":"")} onclick={showProperties}>
      <DocumentTitle text={definitionName||target.name} {scale}/>{target.dirty?" *":""}
    </button>
  {/if}
  <label class="badge">Level ≤<select aria-label="Maximum user level" bind:value={level}>
    {#each [1,2,3,4,5] as n}<option value={n}>{n}</option>{/each}
  </select></label>
</footer>

<dialog bind:this={reloadBox} aria-label="Reload ROM">
  <h2>Discard changes to {target?.name} and reload?</h2>
  <div class="actions"><button class="primary" onclick={()=>reloadBox.close()}>Keep editing</button>
    <button class="destructive" onclick={()=>{reloadBox.close();void reload(true);}}>Discard and reload</button></div>
</dialog>

{#if choosing && grid && currentTab}
  <TableChooser {docs} {grid} pick={(id,index)=>{compared=false;pair=[];currentTab!.localMode=undefined;setReference(currentTab!,docs[id],index);}} onClose={()=>{choosing=false;void focusGrid();}}/>
{/if}
{#if comparingImages}
  <CompareImages {docs} {openPair} onClose={()=>comparingImages=false}/>
{/if}
<dialog class="copyable" bind:this={properties} aria-label="ROM properties">
  {#if target}
    <h2>{target.name}</h2>
    {#if target.path}<p>{target.path}</p>{/if}
    {#if target.definition_method}<p>{target.definition_method}{target.definition_path?" · "+target.definition_path:""}</p>{/if}
    <p>{target.definition || (target.reference?"Reference comparison":"Generated example")} · {tableCount} tables · {target.size} bytes</p>
    <p>Unsaved changes {target.dirty?"Yes":"No"}</p>
    <p>{target.checksum}</p>
    {#each target.regions as region}<p>{regionText(region)} {region.detail}</p>{/each}
    {#each target.warnings as warning}<p>{warning}</p>{/each}
    <div class="actions">
      <button onclick={()=>properties.close()}>Close</button>
      <button disabled={!editable} onclick={()=>{properties.close(); commands?.show("Open");}}>Open with definition…</button>
    </div>
  {/if}
</dialog>
<dialog bind:this={skipBox} aria-label="Save interrupted">
  <h2>Continue saving other ROMs?</h2>
  <p class="copyable">{skipReason}</p>
  <p>Skipped ROMs stay open with their edits.</p>
  <div class="actions"><button onclick={()=>skipBox.close("stop")}>Stop saving</button>
    <button class="primary" onclick={()=>skipBox.close("skip")}>Skip and continue</button></div>
</dialog>
<dialog bind:this={installBox} aria-label="Save before updating">
  <h2>Save changes before installing?</h2>
  {#each unsaved as d}<p>{d.name}{d.reference?" · Resolve temporary edits before installing.":""}</p>{/each}
  {#if draft!==null}<p>Finish editing the active cell before installing.</p>{/if}
  <div class="actions"><button onclick={()=>installBox.close()}>Keep editing</button>
    <button class="primary" disabled={draft!==null || unsaved.some(d=>d.reference)} onclick={()=>{installBox.close();void saveFiles(savable.map(d=>d.id),true,true);}}>Save all and install</button></div>
</dialog>
<dialog bind:this={closeRomBox} aria-label="Close ROM">
  <h2>{target?.reference?"Discard temporary changes to "+target.name+"?":"Save changes to "+target?.name+" before closing?"}</h2>
  <div class="actions"><button onclick={()=>closeRomBox.close()}>Keep editing</button>
    <button class="primary" disabled={target?.reference} onclick={saveAndClose}>Save and close ROM</button>
    <button class="destructive" onclick={()=>closeRom(true)}>Discard and close ROM</button></div>
</dialog>
<dialog bind:this={closeBox} aria-label="Unsaved changes" aria-describedby="close-question">
  <h2 id="close-question">{savable.length?"Save changes before closing?":unsaved.length?"Discard temporary changes?":"Stop recording and close?"}</h2>
  {#if closingRecording}<p>Closing stops the active Logger recording.</p>{/if}
  {#each unsaved as d}
    {#if d.reference}<p>{d.name} · Reference edits are temporary and will be discarded.</p>
    {:else}<label title={d.path}><input type="checkbox" value={d.id} bind:group={closingIds}/> {d.name}</label>{/if}
  {/each}
  {#if closingIds.length<savable.length}<p>Closing discards unchecked changes.</p>{/if}
  <div class="actions"><button bind:this={keepEditing} onclick={()=>closeBox.close()}>Keep editing</button>
    {#if savable.length}<button class="primary" disabled={!closingIds.length} onclick={()=>{closeBox.close();void saveFiles(closingIds,true);}}>Save selected and close</button>{/if}
    <button class="destructive" onclick={()=>finish()}>{unsaved.length?"Discard and close":"Stop recording and close"}</button></div>
</dialog>

{#if importing && grid}
  <TableImport {docs} {grid} {selection} {light} {colors} {paletteName} {fontSize} {compact} source={importing.source} mode={importing.mode}
    pickDefinition={(choices,load,matches)=>definitions.pick(choices,matches,load)}
    applied={view=>{selected=shown;update(view);status="Imported";}} onClose={()=>importing=undefined}/>
{/if}

<dialog bind:this={dialog} aria-labelledby="save-title">
  <form onsubmit={e => { e.preventDefault(); dialog.close(); void save(destination); }}>
    <h2 id="save-title">Save {target?.name} as</h2>
    <label>Temporary file
      <select bind:value={destination}>
        {#each ["copy.bin", "cal1.bin", "cal1b.bin"] as name}<option value={name}>{name}</option>{/each}
      </select>
    </label>
    <div>
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary">Save</button>
    </div>
  </form>
</dialog>
</div>
