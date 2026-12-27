<script lang="ts">
  import { onMount, tick } from "svelte";
  import {protectGridEdges} from "./grid-edges";
  import { invoke } from "@tauri-apps/api/core";
  import { type View, type Position, type Operation, type Palette, differenceScale, heat } from "./document";
  import {breakpointLabels,gridFitLimit,studioAxis} from "./workspace";
  import {differenceLabel,fixedEven,stepDigits,preciseText} from "./numeric";
  import { diameter, studioCopy, studioPaste, pasteSummary, revisePreview, type Revision } from "./analysis";
  import { preview, applyPreview, number, numbers, type LimitedCell, expand, rectangle, loadTransfers, mergeTransfers, transferVolts, type Transfer, type Review } from "./analysis";
  import TransferPlot from "./TransferPlot.svelte";
  import MafTransfers from "./MafTransfers.svelte";
  import TransferImport from "./TransferImport.svelte";
  let importReview:ReturnType<typeof TransferImport>;
  import StudioZoom from "./StudioZoom.svelte";
  import StudioAdjust from "./StudioAdjust.svelte";
  import GridMenu, {menuKey,type Action} from "./GridMenu.svelte";
  import StepButtons from "./StepButtons.svelte";
  import {editSteps,stepKey} from "./edit-steps";
  import StudioReview from "./StudioReview.svelte";
  import Surface from "./Surface.svelte";
  import Curve from "./Curve.svelte";

  let {view, initialPoint, startMaf, paletteName, colors, light, onApplied, onSave, onClose, onOpenMode, fontSize=11, compact=false}: {
    initialPoint?:Position;
    view:View; startMaf:boolean; paletteName:Palette; colors:boolean; light:boolean; onApplied:(v:View)=>void; onClose:(exit:boolean)=>void;
    onSave:()=>Promise<boolean>; onOpenMode?:(index:number)=>void; fontSize?:number; compact?:boolean;
  } = $props();
  let modal: HTMLDialogElement;
  let zoomTools:ReturnType<typeof StudioZoom>;
  let adjustTools=$state<ReturnType<typeof StudioAdjust>>();
  let cellMenu:ReturnType<typeof GridMenu>;
  // Studio presents curves horizontally in either storage orientation.
  const vertical=$derived(view.cells[0].length===1);
  const axis=$derived(vertical?view.y:view.x);
  const width=$derived(axis.length);
  const height=$derived(vertical?1:view.cells.length);
  const xUnit=$derived(vertical?view.y_unit:view.x_unit);
  const axisUnits=$derived([
    height>1 && view.y_unit && "Rows  "+view.y_unit,
    xUnit && "Columns  "+xUnit
  ].filter(Boolean).join("   ·   "));
  const canExpandX=$derived(axis[0].editable);
  const canExpandY=$derived(height>1 && view.y[0].editable);
  const singleAxis=$derived(height>1 && canExpandX!==canExpandY ? (canExpandX?"X":"Y") : "");
  const locked=$derived(view.tables[view.active].locked);
  const original=$derived(view.cells.flat().map(cell=>cell.real));
  let operation=$state("edit"), method=$state(""), boundary=$state("hold");
  let selections=$state.raw<Record<string,number[]>>({Source:[],Result:[],Difference:[]});
  let cursor=$state(0), anchor=0;
  let region=$state.raw<number[]>([]);
  let viewport=$state<HTMLDivElement>(), discard:HTMLDialogElement;
  let panel:HTMLFieldSetElement, catalogInput=$state<HTMLInputElement>();
  let discardReason=$state<"reload"|"close"|"setting">("close"), discardAction:()=>void;
  let input=$state<HTMLInputElement>(), editing=$state(false);
  let notice=$state("");
  let history=$state.raw<{values:number[];limited:LimitedCell[]}[]>([]), step=$state(0);
  let draft=$state(""), x=$state(""), y=$state("");
  let draftTouched=false;
  let reviewedX=$state(""), reviewedY=$state("");
  let result=$state.raw<Review>(), error=$state(""), busy=$state(false);
  const axesDraft=$derived(!!result && operation==="resample" && (reviewedX!==x || reviewedY!==y));
  let applied=$state(false);
  let applying=false, saveAfterApply=false;
  let proposal=$state.raw<{kind:"repair"|"smoothing";values:number[];limited:LimitedCell[];fromGrid:boolean}>();
  let smoothConfirm:HTMLDialogElement;
  let repairButton=$state<HTMLButtonElement>(), smoothButton=$state<HTMLButtonElement>();
  let generated=$state.raw<number[]>([]);
  let layer=$state("Source"), plot=$state("Grid");
  let surfaceActive=$state(false);
  const plotId=$props.id();
  // Keep an existing camera and its display settings across slices. A direct
  // grid-to-curve transition still uses the lightweight SVG renderer alone.
  function choosePlot(next:string){
    surfaceActive=next==="Surface" || (surfaceActive && (next==="Row" || next==="Column"));
    plot=next;
    if(grid)void tick().then(revealCursor);
  }
  let expanded=$state(false),options=$state(true),linked=$state(false);
  let relative=$state("original"),strength=$state(100);
  let issues=$state.raw<number[]>([]);
  let reference=$state<HTMLDivElement>();
  const split=$derived(plot==="Split" && !!result);
  const overview=$derived(plot==="Overview");
  const grid=$derived(overview || ["Grid","Split","Linear","Folded"].includes(plot));
  const gridWidth=$derived(plot==="Linear"?256:plot==="Folded"?16:width);
  const linkedSelection=$derived(linked||split);
  const selected=$derived(selections[layer]);
  let transfers=$state.raw<Transfer[]>([]), source=$state("current"), pasted=$state("");
  let managing=$state(false), loaded=$state(false);
  let manager=$state<ReturnType<typeof MafTransfers>>();
  let catalogLoaded=$state(false), manualUnit=$state("");
  let sourceEdited=false,targetEdited=false;
  let from=$state("3"), to=$state("3"), unit=$state("in"), pullup=$state("4700"), series=$state("0"), multiplier=$state("1"), floor=$state(true);
  type MafDestination={
    mode:{index:number|null; status:string; mismatch:boolean};
    volts:number[]; volts_from_definition:boolean; preset:"MS41"|"MS43"|null; flow_unit:string|null;
  };
  let destination=$state.raw<MafDestination>(), preset=$state("Custom");
  let nextMode:number|undefined;
  const maf=$derived(operation==="maf");
  const transfer=$derived(transfers.find(t=>"record:"+t.id===source));
  const pasteValues=$derived.by(()=>{
    if(source!=="paste")return;
    try{return numbers(pasted,256);}catch{return;}
  });
  const p=$derived(result?.preview);
  const externalFlow=$derived(maf && source!=="current");
  const targetUnit=$derived(destination?.flow_unit || manualUnit);
  const needUnit=$derived(externalFlow && !targetUnit);
  const displayUnit=$derived(!maf?view.unit:(transfer || pasteValues) && !p?"kg/hr":targetUnit || view.unit);
  const local=$derived(history[step]?.values ?? original);
  const sourceLimits=$derived(maf?[]:history[step]?.limited??[]);
  const resultLimits=$derived.by(()=>{
    if(!p)return [];
    if(operation!=="edit" || !sourceLimits.length)return p.limited;
    return mergeLimits(p.values,p.limited,sourceLimits);
  });
  const visibleLimits=$derived(layer==="Source"?sourceLimits:resultLimits);
  const activeLimits=$derived(p?resultLimits:sourceLimits);
  const limitMap=$derived(new Map(visibleLimits.map(v=>[v.index,v])));
  const selectedLimit=$derived(limitMap.get(cursor));
  const peakLimit=$derived(maf?activeLimits.reduce<LimitedCell|undefined>(
    (peak,cell)=>!peak||cell.requested>peak.requested?cell:peak,undefined):undefined);
  const requestedFlow=$derived(maf && p && layer==="Result" && p.limited.length?p.calculated:undefined);
  function mergeLimits(values:number[],limits:LimitedCell[],previous:LimitedCell[],touched:number[]=[]){
    const skip=new Set([...touched,...limits.map(v=>v.index)]);
    return [...previous.filter(v=>values[v.index]===v.stored&&!skip.has(v.index)),...limits].sort((a,b)=>a.index-b.index);
  }
  async function visit(indices:number[],label:string){
    if(editing || !indices.length)return;
    if(p && layer!=="Result")showLayer("Result");
    const next=(indices.indexOf(cursor)+1)%indices.length;
    if(!grid||overview)choosePlot("Grid");
    select(indices[next]);
    notice=label+" "+(next+1)+" of "+indices.length;
    await tick();
    revealCursor();
  }
  const edits=$derived(local.reduce((n,v,i)=>n+Number(v!==original[i]),0));
  const originalX=$derived(axis.map(c=>c.real).join(" "));
  const originalY=$derived(height===1?"":view.y.map(c=>c.real).join(" "));
  // Once a resampling preview is invalidated, its breakpoints are an unsaved draft again.
  const customAxes=$derived((x!==originalX || y!==originalY) && (!result || operation!=="resample" || axesDraft));
  const tasks=$derived([
    {id:"edit",name:"Edit cells"},
    {id:"resample",name:"Resample axes"},
    ...(original.length===256 && !locked?[{id:"maf",name:"MAF scaling"}]:[])
  ]);
  const sourceValues=$derived(maf?p?.source??transfer?.flow_values_kg_per_hr??pasteValues??original:local);
  const compared=$derived(relative==="source"?sourceValues:original);
  const shown=$derived(!p || layer==="Source" ? sourceValues
    : layer==="Result"?p.values:p.values.map((v,i)=>v-compared[i]));
  const alternate=$derived(layer==="Source"?p?.values:sourceValues);
  const compareSource=$derived(layer==="Difference" && relative==="source");
  const changeAtCursor=$derived((p?.values[cursor]??0)-(compareSource?sourceValues:original)[cursor]);
  const count=$derived(pasted.trim()?pasted.trim().split(/[\s,;]+/).length:0);
  const flowRatio=$derived.by(()=>{
    try{
      const d=number(to)/number(from),k=d*d*number(multiplier);
      if(number(from)>0&&number(to)>0&&Number.isFinite(k))return {diameter:fmt(d),change:fmt(100*(k-1))};
    }catch{/* Incomplete input */}
  });
  function ratio(a:string,b:string,area=false){
    try{
      const first=number(a),second=number(b);
      if(first>0 && (area?second>0:second>=0)){
        const value=area?(second/first)**2:first/(first+second);
        if(isFinite(value))return "×"+fmt(value);
      }
    }catch{/* Component drafts may be incomplete while typing. */}
    return "—";
  }
  const low=$derived(Math.min(...shown,...(split && alternate?alternate:[])));
  const high=$derived(Math.max(...shown,...(split && alternate?alternate:[])));
  const delta=$derived(differenceScale(light,Math.max(-low,high)));
  // Catalogs and pasted transfers use the standard axis, even with a custom destination.
  const transferAxis=$derived(maf && layer==="Source" && !!(transfer || pasteValues));
  const volts=$derived(transferAxis ? transferVolts
    : p?.volts.length ? p.volts : maf ? destination?.volts : undefined);
  const folded=$derived(volts??(layer==="Source" || !p?.axes_changed?view.folded_volts:undefined));
  const voltageLabel=$derived(transferAxis || (maf && !destination?.volts_from_definition)
    ? "Standard voltage axis" : "Definition voltage axis");
  const cols=$derived(volts?.slice(0,width) ?? (layer!=="Source" ? p?.x : undefined) ?? axis.map(c=>c.real));
  const rows=$derived(height===1?[0]:volts?.filter((_,i)=>i%width===0) ?? (layer!=="Source" ? p?.y : undefined) ?? view.y.map(c=>c.real));
  const gridCols=$derived(volts?.slice(0,gridWidth)??cols);
  const gridRows=$derived(volts?.filter((_,i)=>i%gridWidth===0)??rows);
  const marks=$derived(new Set(selected));
  const locations=$derived(issues.length?issues:layer!=="Source"?p?.marked??[]:[]);
  const flagged=$derived(new Set(locations));
  const flagLabel=$derived(issues.length?"Suspected anomaly":maf?"Negative flow set to zero":"Extrapolated");
  const flagReason=$derived(!issues.length && !maf?"Extrapolated · outside the source range":flagLabel);
  function flagSummary(count:number,total:number,label:string){
    if(!count)return "0 "+label;
    const percent=100*count/total;
    const share=percent<1?"<1":percent>99 && count<total?">99":Math.round(percent);
    return count+" "+label+" ("+share+"%)";
  }
  const inResult=$derived(layer==="Result");
  const editable=$derived(!overview && !maf && !locked && layer!=="Difference");
  const baseline=$derived(inResult?generated:original);
  const canUndo=$derived(editable && (inResult?result?.can_undo:step>0));
  const canRedo=$derived(editable && (inResult?result?.can_redo:step<history.length-1));
  const fmt=(v:number)=>Number(v.toPrecision(7)).toString();
  const decimals=$derived(Math.max(maf?4:0,view.cells[0][0].text.split(".")[1]?.length??0,stepDigits(view.step)));
  const headers=(values:number[])=>volts?breakpointLabels(values,3):studioAxis(values);
  const colNames=$derived(headers(gridCols)),rowNames=$derived(headers(gridRows));
  const valueLabel=(v:number)=>layer==="Difference"?differenceLabel(v,decimals):fixedEven(v,decimals);
  const labels=$derived(shown.map(valueLabel));
  const readout=(i:number)=>maf || Number(labels[i])===shown[i]?labels[i]:fmt(shown[i]);
  const font=$derived(Math.round(fontSize*96/72));
  const area=$derived(region.length ? (height===1?region.length+" points":
    (region.at(-1)!%width-region[0]%width+1)+" × "+(Math.floor(region.at(-1)!/width)-Math.floor(region[0]/width)+1)):"");

  onMount(()=>{
    if(startMaf)operation="maf";
    modal.showModal();
    reload();
    // Keep the editor's point in storage order. A cursor alone is not an edit selection.
    if(initialPoint)cursor=anchor=(initialPoint.row??0)*view.x.length+(initialPoint.col??0);
    void tick().then(focusCell);
  });
  function reload(){
    reset();
    history=[{values:original,limited:[]}];
    cursor=anchor=step=0;
    region=[];
    selections={Source:[],Result:[],Difference:[]};
    draft="";
    panel.scrollTop=0;
    reviewedX=x=originalX;
    reviewedY=y=originalY;
  }
  $effect(()=>{
    if(!maf || loaded)return;
    loaded=true;
    void loadMaf();
  });
  function discardPreview(){
    if(result)void invoke("discard_preview",{token:result.token});
    result=undefined;
    generated=[];
  }
  function reset(){
    discardPreview();
    if(plot==="Split" || !maf && ["Linear","Folded","Transfer"].includes(plot))choosePlot("Grid");
    issues=[];error=notice=""; layer="Source";
  }
  function confirmDiscard(reason:typeof discardReason,action:()=>void){
    discardReason=reason;
    discardAction=action;
    discard.showModal();
  }
  let exitAfterClose=false;
  export function requestExit(){
    if(manager && !manager.canLeave())return;
    if(!modal.open)exitAfterClose=true; // The dialog close event runs on the next frame.
    else if(!discard.open)leave(false,undefined,true);
  }
  function leave(reloading=false,mode?:number,exit=false){
    if(busy)return;
    const action=reloading?reload:()=>{nextMode=mode;exitAfterClose=exit;modal.close();};
    if((editing && draftTouched) || (p?.changed && !maf) || edits || customAxes){
      confirmDiscard(reloading?"reload":"close",action);
    }else action();
  }
  function chooseTask(next:string){
    options=true;
    panel.scrollTop=0;
    if(operation===next)return;
    const change=()=>{
      operation=next;
      reset();
      showLayer("Source");
    };
    changeSource(change);
  }
  function setting(select:HTMLSelectElement,previous:string,update:(v:string)=>void){
    const value=select.value;
    function changeSetting(){
      update(value);
      reset();
    }
    if(result?.can_undo){
      select.value=previous;
      confirmDiscard("setting",changeSetting);
    }else changeSetting();
  }
  function showLayer(name:string){
    panel.scrollTop=0;
    if(linkedSelection)setSelection(selected);
    else if(name!==layer){
      anchor=selections[name][0]??cursor;
      cursor=selections[name].at(-1)??cursor;
    }
    if(name==="Difference" && split)choosePlot("Grid");
    issues=[];layer=name;notice=error="";
    draft=String(shown[cursor]);
    if(grid)void tick().then(revealCursor);
  }
  function setSelection(indices:number[]){
    selections=linkedSelection?{Source:indices,Result:indices,Difference:indices}:{...selections,[layer]:indices};
  }
  function scrollPair(source:HTMLDivElement,dest?:HTMLDivElement){
    if(!dest)return;
    if(Math.abs(dest.scrollLeft-source.scrollLeft)>1)dest.scrollLeft=source.scrollLeft;
    if(Math.abs(dest.scrollTop-source.scrollTop)>1)dest.scrollTop=source.scrollTop;
  }
  async function goToMark(dir:number){
    const index=locations.indexOf(cursor);
    const next=index<0?(dir>0?0:locations.length-1):(index+dir+locations.length)%locations.length;
    if(!grid)choosePlot("Grid");
    cursor=anchor=locations[next];
    draft=String(shown[cursor]);
    notice=(issues.length?"Anomaly ":"Extrapolated ")+(next+1)+" of "+locations.length;
    await tick();
    focusCell()?.scrollIntoView({block:"center",inline:"center"});
  }
  function select(i:number,shift=false,add=false){
    cursor=i;
    if(!shift) anchor=i;
    setSelection(shift ? rectangle(anchor,i,gridWidth) : add ? (selected.includes(i)?selected.filter(n=>n!==i):[...selected,i]):[i]);
    draft=String(shown[i]);
  }
  function revealCursor(){
    viewport?.querySelector<HTMLElement>('td[tabindex="0"]')?.scrollIntoView({block:"nearest",inline:"nearest"});
  }
  function focusCell(){
    const cell=viewport?.querySelector<HTMLElement>('[data-testid="analysis-'+cursor+'"]');
    cell?.focus();
    return cell;
  }
  async function begin(text?:string){
    if(!editable || busy)return;
    if(!marks.has(cursor))select(cursor);
    draftTouched=text!==undefined;
    editing=true; draft=text??String(shown[cursor]); error="";
    await tick();
    input?.focus();
    if(!draftTouched)input?.select();
  }
  function navigate(e:KeyboardEvent){
    if(busy)return;
    if(editing){
      if(e.key==="Enter" || e.key==="Escape"){
        e.preventDefault();
        if(e.key==="Enter")void edit();
        else {editing=false; draft=String(shown[cursor]); error=""; void tick().then(focusCell);}
      }
      return;
    }
    if(menuKey(e)){context(e,cursor);return;}
    if(e.ctrlKey || e.metaKey){
      if(["0","+","=","-"].includes(e.key)){
        e.preventDefault();
        if(!overview)zoomTools.change(e.key==="0"?0:e.key==="-"?-1:1);
      }else if(e.key.toLowerCase()==="a"){
        e.preventDefault();
        setSelection(shown.map((_,i)=>i));
      }else if(e.shiftKey && e.key.toLowerCase()==="c"){
        e.preventDefault();
        void copy(true);
      }
      return;
    }
    // Qt starts an ordinary cell draft for printable keys left after Studio shortcuts.
    if(editable && (e.key==="F2" || e.key==="Enter" || (!e.altKey && e.key.length===1))){
      e.preventDefault();void begin(e.key.length===1?e.key:undefined);return;
    }
    const move:Record<string,number>={ArrowLeft:-1,ArrowRight:1,ArrowUp:-gridWidth,ArrowDown:gridWidth};
    if(!(e.key in move)) return;
    e.preventDefault();
    const next=cursor+move[e.key];
    if(next<0 || next>=shown.length || (e.key==="ArrowLeft" && cursor%gridWidth===0) || (e.key==="ArrowRight" && cursor%gridWidth===gridWidth-1))return;
    select(next,e.shiftKey);
    focusCell();
  }
  function changeSource(action:()=>void){
    if(result?.can_undo)confirmDiscard("setting",action);
    else action();
  }
  function record(values:number[],limited:LimitedCell[]=[],touched:number[]=[]){
    const merged=mergeLimits(values,limited,sourceLimits,touched);
    reset();
    if(values.every((v,i)=>v===local[i]) && merged.length===sourceLimits.length && merged.every((cell,i)=>cell.requested===sourceLimits[i].requested && cell.index===sourceLimits[i].index))return;
    history=[...history.slice(0,step+1),{values,limited:merged}].slice(-100);
    step=history.length-1;
  }
  async function revise(action:Revision,selection?:number[]){
    if(!result || busy)return;
    busy=true;notice=error="";
    try{
      const updated=await revisePreview(view,result,action);
      if(action.kind==="adjust" && updated.preview.values.every((v,i)=>v===shown[i]))
        notice="The adjustment did not change any selected value.";
      result=updated;
      issues=[];
      editing=false;
      if(selection)setSelection(selection);
    }catch(e){error=String(e);}
    finally{busy=false;}
    if(!editing)draft=String(shown[cursor]);
    await tick();
    if(editing)input?.focus();else focusCell();
  }
  async function adjust(operation:Operation,amount:number){
    if(!editable || busy || editing || !selected.length)return;
    if(inResult)return revise({kind:"adjust",operation,amount,selected});
    busy=true;notice=error="";
    try{
      const {id,revision,table}=view;
      const {values,limited,edited}=await invoke<{values:number[];limited:LimitedCell[];edited:boolean}>("adjust_studio",{
        id,revision,table,request:{source:local,selected,operation,amount}
      });
      if(!edited && !limited.length)notice="The adjustment did not change any selected value.";
      else changeSource(()=>{
        // Qt invalidates Result even when the proposed Source edit rounds back.
        const previous=local;
        record(values,limited,selected);
        draft=String(local[cursor]);
        notice=local===previous?"Rounded to the same values. Preview again.":"";
      });
    }catch(e){error=String(e);}
    finally{busy=false;}
    await tick();
    focusCell();
  }
  async function adjustOperand(operation:Operation,amount:number){
    await adjust(operation,amount);
    const failure=error;
    error="";
    return failure;
  }
  async function analyze(op:"detect"|"repair"|"smooth",fromGrid=false){
    if(maf || layer==="Difference" || editing || busy || (op!=="detect" && !editable))return;
    busy=true;notice=error="";
    try{
      const {id,revision,table}=view;
      const {values,marked,limited}=await invoke<{values:number[];marked:number[];limited:LimitedCell[]}>("studio_operation",{
        id,revision,table,request:{token:inResult?result?.token:null,source:inResult?[]:local,
          operation:op,strength:op==="smooth"?strength:undefined,selected:op==="repair"?selected:[]}
      });
      if(op==="detect"){
        issues=marked;
        setSelection(marked);
        notice=marked.length+" suspicious "+(marked.length===1?"value":"values")+" selected. No data changed.";
        if(marked.length){
          cursor=anchor=marked[0];
          draft=String(shown[cursor]);
          choosePlot("Grid");
          await tick();
          focusCell()?.scrollIntoView({block:"center",inline:"center"});
        }
      }else proposal={kind:op==="repair"?"repair":"smoothing",values,limited,fromGrid};
    }catch(e){error=String(e);}
    finally{busy=false;}
  }
  function finishReview(accepted:boolean){
    if(!proposal)return;
    const {kind,values,limited,fromGrid}=proposal;
    proposal=undefined;
    const restore=()=>fromGrid?focusCell():(kind==="repair"?repairButton:smoothButton)?.focus();
    if(!accepted){
      restore();
      return;
    }
    if(layer==="Source"){
      record(values,limited);
      draft=String(local[cursor]);
      notice="Source reviewed. Preview again before applying changes.";
      if(plot==="Grid")focusCell();
      else restore();
      return;
    }
    // Keep the user's Result selection and generated axes.
    const changes:[number,number][]=[];
    const requested=new Map(limited.map(v=>[v.index,v.requested]));
    for(let i=0;i<values.length;i++)if(values[i]!==shown[i]||requested.has(i))changes.push([i,requested.get(i)??values[i]]);
    if(changes.length)void revise({kind:"edit",changes});
    else {
      notice="The reviewed values already match Result.";
      restore();
    }
  }
  function moveHistory(redo:boolean){
    if(busy || editing || !(redo?canRedo:canUndo))return;
    if(inResult)return revise({kind:redo?"redo":"undo"});
    changeSource(()=>{
      step+=redo?1:-1;
      reset();
      draft=String(local[cursor]);
    });
  }
  async function change(touched:number[],value:(i:number)=>number,pasteNotice=""){
    if(!editable || busy)return;
    if(!touched.length){error="No numeric cells to paste.";return;}
    if(inResult){
      await revise({kind:"edit",changes:touched.map(i=>[i,value(i)])},touched);
      if(pasteNotice && !error)notice=pasteNotice;
      return;
    }
    const values=local.slice();
    for(const i of touched)values[i]=value(i);
    busy=true;
    try{
      const {id,revision,table}=view;
      const checked=await invoke<{values:number[];limited:LimitedCell[]}>("studio_operation",{
        id,revision,table,request:{operation:"edit",source:values,selected:touched}
      });
      changeSource(()=>{
        record(checked.values,checked.limited,touched);
        setSelection(touched);editing=false;
        draft=String(local[cursor]);
        notice=pasteNotice || (edits?"":"Source matches the table.");
        void tick().then(focusCell);
      });
    }catch(e){error=String(e);}
    finally{busy=false;}
    await tick();
    if(editing && !discard.open)input?.focus();
  }
  function edit(){
    if(busy || !editable)return;
    if(!draftTouched){
      editing=false;
      if(input===document.activeElement)void tick().then(focusCell);
      return;
    }
    try{
      const value=number(draft);
      void change(selected.length?selected:[cursor],()=>value);
    } catch(e){
      error=String(e);
      if(editing)void tick().then(()=>input?.focus());
    }
  }
  type Reference={name:string;values:number[];cols:number[];rows:number[]};
  async function copy(whole:boolean,event?:ClipboardEvent,indices=selected,peer?:Reference){
    if(editing)return;
    event?.preventDefault();
    const values=peer?.values??shown, axes=peer?.rows??gridRows;
    const text=studioCopy(values.map(v=>preciseText(valueLabel(v),v)),peer?.cols??gridCols,axes.length===1?[]:axes,whole?undefined:indices);
    if(!text)return;
    try{
      if(event)event.clipboardData?.setData("text/plain",text);
      else await navigator.clipboard.writeText(text);
      notice=peer?"Copied from "+peer.name+".":whole?"Copied the active table.":"Copied the selected cells.";
    }catch{error="Could not copy the table.";}
  }
  async function paste(event?:ClipboardEvent){
    if(editing || !editable || busy)return;
    event?.preventDefault();
    const before=shown, indices=selected, start=cursor, destination=layer;
    try{
      const text=event?event.clipboardData?.getData("text/plain")??"":await navigator.clipboard.readText();
      if(!modal?.open || editing || busy || !editable || layer!==destination || shown!==before || indices!==selected || cursor!==start)return;
      const pasted=studioPaste(shown,text,width,selected,cursor);
      if(pasted.touched.length)await change(pasted.touched,i=>pasted.values[i],pasteSummary(pasted));
      else notice=pasteSummary(pasted);
    }catch(e){error=e instanceof Error && !(e instanceof DOMException)?e.message:"Could not paste. Try Ctrl+V in the grid.";}
  }
  function context(e:MouseEvent|KeyboardEvent,i:number,peer?:Reference){
    if(busy || editing || e.target instanceof HTMLInputElement)return;
    // Only commands that change the target move the cursor. Copy and Escape leave it alone.
    const inside=marks.has(i), target=inside?selected:[i];
    const prepare=()=>{
      if(!inside)select(i);
      else cursor=i;
      focusCell();
    };
    const actions:Action[]=[];
    const edit=editable && !peer && adjustTools;
    if(edit){
      actions.push(
        {name:target.length>1?"Edit "+target.length+" selected cells…":"Edit value…",icon:"set-value",key:"F2",
          run:()=>{prepare();void begin();}},
        ...(target.length>1?[{name:"Set selected cells…",icon:"set-value",run:()=>{prepare();edit.setValue();}}]:[]),
        {name:"Adjust",icon:"adjust",submenu:edit.adjustments(prepare)},
        {name:"Undo",icon:"undo",key:"Ctrl+Z",separator:true,disabled:!canUndo,run:()=>moveHistory(false)},
        {name:"Redo",icon:"redo",key:"Ctrl+Y",disabled:!canRedo,run:()=>moveHistory(true)}
      );
    }
    actions.push(
      {name:inside?"Copy selection":"Copy cell",icon:"copy",key:inside&&!peer?"Ctrl+C":undefined,
        separator:!!edit,run:()=>copy(false,undefined,target,peer)},
      {name:"Copy table",icon:"copy-table",key:peer?undefined:"Ctrl+Shift+C",run:()=>copy(true,undefined,target,peer)}
    );
    if(peer){
      actions.push({name:"Switch to this layer",separator:true,run:()=>{
        showLayer(peer.name);
        void tick().then(focusCell);
      }});
    }else{
      if(edit){
        actions.push(
          {name:"Paste",icon:"paste",key:"Ctrl+V",run:()=>{prepare();void paste();}},
          {name:"Interpolate selection",icon:"interpolate",separator:true,disabled:target.length<2,run:()=>adjust("interpolate",0)},
          {name:"Repair selection…",run:()=>{prepare();void analyze("repair",true);}},
          {name:"Grow selection",icon:"grow-selection",separator:true,disabled:target.length===shown.length,
            run:()=>{prepare();setSelection(expand(target,width,height));}}
        );
      }
      actions.push(
        {name:"Clear selection",icon:"clear-selection",separator:!edit,disabled:!selected.length,run:()=>setSelection([])},
        {name:"Select all",key:"Ctrl+A",run:()=>setSelection(shown.map((_,index)=>index))}
      );
      if(maf)actions.push({name:"Manage transfers…",separator:true,run:()=>managing=true});
    }
    void cellMenu.openCell(e,actions);
  }
  function capture(){
    const indices=selections.Source.slice().sort((a,b)=>a-b);
    if(!indices.length){error="Select a source region.";return false;}
    const first=indices[0],last=indices.at(-1)!;
    const cells=rectangle(first,last,width);
    if(first%width>=last%width || height>1 && Math.floor(last/width)===Math.floor(first/width) ||
        cells.length!==indices.length || indices.some((n,i)=>cells[i]!==n)){
      error=height===1?"Select at least two contiguous curve points.":"Select one rectangle with at least 2 × 2 cells.";
      return false;
    }
    return useRegion(indices);
  }
  function useRegion(indices:number[],selectRegion=false){
    const changed=region.length!==indices.length || region.some((i,n)=>i!==indices[n]);
    const applyRegion=()=>{
      if(changed)reset();
      region=indices;
      if(selectRegion){
        showLayer("Source");
        setSelection(region);
        cursor=anchor=0;
      }
    };
    if(changed && result?.can_undo){
      confirmDiscard("setting",applyRegion);
      return false;
    }
    applyRegion();
    return true;
  }
  async function padding(){
    busy=true;
    try{
      const review=await preview(view,{operation:"padding",source:local});
      return useRegion(review.preview.marked,true);
    }catch(e){error=String(e);return false;}
    finally{busy=false;}
  }
  async function loadMaf(){
    busy=true;
    try{
      destination=await invoke<MafDestination>("maf_destination",{id:view.id,revision:view.revision,table:view.table});
      setPreset(destination.preset??"Custom");
      const rows=await loadTransfers();
      transfers=rows??[];
      catalogLoaded=rows!==null;
    }catch(e){error=String(e);}
    finally{busy=false;}
  }
  function setPreset(name:string){
    preset=name;
    if(name==="MS41")pullup="8980";
    if(name==="MS43")pullup="4700";
    reset();
  }
  async function closeStudio(){
    discardPreview();
    onClose(exitAfterClose);
    if(nextMode!==undefined){
      await tick();
      onOpenMode?.(nextMode);
    }
  }
  function changeUnit(select:HTMLSelectElement){
    try {
      const next=select.value;
      [from,to]=[diameter(from,unit,next),diameter(to,unit,next)];
      unit=next;
      error="";
    } catch(e) {select.value=unit; error=String(e);}
  }
  function useTransfer(id:string){
    source=id;
    const presetDiameter=transfer?.default_tube_diameter_in;
    if(presetDiameter){
      const nominal=diameter(String(presetDiameter),"in",unit);
      if(!sourceEdited)from=nominal;
      if(!targetEdited)to=nominal;
    }
    reset();
  }
  function saved(rows:Transfer[]){
    const previous=transfer;
    managing=false;
    transfers=rows;
    catalogLoaded=true;
    if(previous && previous!==transfer)useTransfer(transfer?source:"current");
  }
  async function load(input:HTMLInputElement){
    const file=input.files?.[0];
    input.value="";
    if(!file)return;
    error=""; busy=true;
    try{
      const incoming=await importReview.review(await file.text(),transfers);
      if(!incoming)return;
      transfers=mergeTransfers(transfers,incoming);
      catalogLoaded=true;
      useTransfer("record:"+incoming[0].id);
    } catch(e){error=String(e);}
    finally{busy=false;}
  }
  async function calculate(full=false,replace=false){
    if(full && !region.length && selections.Source.length && !capture())return;
    if(full && !region.length && !await padding())return;
    if(full && result?.can_undo && !replace){
      confirmDiscard("setting",()=>void calculate(true,true));
      return;
    }
    busy=true;notice=error="";
    try{
      const request={operation:full?"expand":operation,selected:operation==="resample"?region:[],source:maf?[]:local};
      if(operation==="resample"){
        Object.assign(request,{method,boundary,quantize_axes:true});
        if(!full)Object.assign(request,{x:numbers(x,width),y:height===1?[]:numbers(y,height)});
      }
      if(maf)Object.assign(request,{maf:{
        source:source==="paste"?numbers(pasted,256):transfer?.flow_values_kg_per_hr??[],
        target_flow_unit:manualUnit,
        source_diameter:number(from),target_diameter:number(to),unit,pullup:number(pullup),
        series:number(series),multiplier:number(multiplier),floor
      }});
      result=await preview(view,request);
      generated=result.preview.values;
      if(full){x=result.preview.x.join(" ");y=result.preview.y.join(" ");}
      reviewedX=x; reviewedY=y;
      if(!linkedSelection)selections={Source:selections.Source,Result:[],Difference:[]};
      showLayer("Result");
    }catch(e){error=String(e);}
    finally{busy=false;}
  }
  async function save(){
    busy=true;error="";
    try{
      notice=await onSave()?"Saved "+view.name+". Unapplied edits stay in Studio.":"Save canceled.";
    }catch(e){error=String(e);}
    finally{busy=false;}
  }
  async function apply(){
    if(!result || busy || editing || axesDraft || result.preview.blocked)return;
    const changed=result.preview.changed>0;
    applying=busy=true;
    try{
      const updated=await applyPreview(view,result.token);
      if(changed)onApplied(updated);
      if(maf){
        result=undefined;
        modal.close();
        return;
      }
      // Rebuild Source from the parent editor's committed values and stored axes.
      await tick();
      result=undefined;
      reload();
      applied=true;
      choosePlot("Grid");
      method="";
      notice=changed?"Applied to the table as one Undo step.":"The result already matches the table. No Undo step added.";
      await tick();
      focusCell();
      if(saveAfterApply)await save();
    }catch(e){error=String(e);}
    finally{applying=busy=saveAfterApply=false;}
  }
  function point(pos:Position){select((pos.row??0)*width+(pos.col??0));}
  const cursorRow=$derived(Math.floor(cursor/width)), cursorCol=$derived(cursor%width);
  function graphFor(section:string){
    const values=(vertical?[view.cells.flat()]:view.cells).map((row,r)=>row.map((cell,c)=>{
      const i=r*width+c; return {...cell,real:shown[i],text:readout(i)};
    }));
    // A folded MAF grid represents a single voltage axis across all its cells.
    const xs=folded && section==="Row"?folded.slice(cursorRow*width,(cursorRow+1)*width):cols;
    const ys=folded && section==="Column"?folded.filter((_,i)=>i%width===cursorCol):rows;
    const voltage=folded?{x_label:"Voltage (V)",x_unit:"V"}:{};
    const data={...view,folded_volts:folded,unit:displayUnit,cells:values,x_label:vertical?view.y_label:view.x_label,x_unit:xUnit,
      x:axis.map((v,i)=>({...v,real:xs[i],text:fmt(xs[i])})),
      y:(vertical?view.x:view.y).map((v,i)=>({...v,real:ys[i],text:fmt(ys[i])}))};
    if(section==="Row") return {...data,...voltage,cells:[values[cursorRow]]};
    if(section==="Column")return {...data,x:data.y,x_label:data.y_label,x_unit:data.y_unit,...voltage,cells:[values.map(r=>r[cursorCol])]};
    return data;
  }
  const graph=$derived(graphFor(surfaceActive?"Surface":plot));
  function shortcut(e:KeyboardEvent){
    if(!(e.target instanceof HTMLElement) || (!applying && e.target.closest("dialog")!==modal))return;
    if(!maf && (e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase()==="s"){
      e.preventDefault();e.stopPropagation();
      // The Apply button can lose focus while Rust commits the new revision.
      if(applying)saveAfterApply=true;
      else if(!busy)void save();
      return;
    }
    if(busy || editing || !editable || e.target.closest("input,textarea,select,[role=menu]"))return;
    if(!(e.ctrlKey||e.metaKey)){
      if(e.altKey || !e.target.closest('[role="grid"]') || !selected.length)return;
      const amount=stepKey(editSteps(view),e.key,e.shiftKey);
      if(amount!==undefined || e.key==="*"){
        e.preventDefault();e.stopPropagation();
        if(amount!==undefined)void adjust("increment",amount);
        else adjustTools?.multiplySelection();
      }
      return;
    }
    if(e.key.toLowerCase()==="z" || e.key.toLowerCase()==="y"){
      e.preventDefault(); e.stopPropagation();
      void moveHistory(e.key.toLowerCase()==="y" || e.shiftKey);
    }
  }
</script>

<svelte:window onkeydowncapture={shortcut} />
<dialog bind:this={modal} class:expanded aria-label="Map Studio" onclose={closeStudio} oncancel={e=>{if(e.target===modal){e.preventDefault();leave();}}}>
  <header>
    <h1>Map Studio</h1>
    <span class="identity" title={view.table+" — "+view.name}>{view.table} · {view.name}</span>
    <div class="tasks" role="group" aria-label="Task">
      {#each tasks as task}
        <button aria-pressed={operation===task.id} disabled={busy || editing}
          onclick={()=>chooseTask(task.id)}>{task.name}</button>
      {/each}
    </div>
    <button class="toggle" aria-label={options?"Hide options":"Show options"} aria-expanded={options}
      title={options?"Hide options":"Show options"} onclick={()=>options=!options}>
      <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" aria-hidden="true">
        <rect x="1" y="2" width="14" height="12" rx="1"/><path d="M10 2v12"/>
        <path d={options?"M4 6l2 2-2 2":"M7 6L5 8l2 2"}/>
      </svg>
    </button>
    <button class="toggle" aria-label={expanded?"Restore Studio":"Maximize Studio"}
      title={expanded?"Restore Studio":"Maximize Studio"} onclick={()=>expanded=!expanded}>
      <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" aria-hidden="true">
        {#if expanded}<path d="M5 5V2h9v9h-3"/><rect x="2" y="5" width="9" height="9"/>
        {:else}<rect x="2" y="2" width="12" height="12"/>{/if}
      </svg>
    </button>
    <button class="toggle" aria-label="Close Studio" title="Close Studio (Esc)" disabled={busy} onclick={()=>leave()}>
      <svg width="16" height="16" viewBox="0 0 16 16" stroke="currentColor" stroke-width="1.75" aria-hidden="true">
        <path d="M3 3l10 10M13 3L3 13"/>
      </svg>
    </button>
  </header>
  <div class="work" class:wide={!options}>
    <div class="review" aria-busy={busy}>
      <div class="line bar" class:withSteps={editable}>
        <div class="layers" role="group" aria-label="View">
          {#each ["Source","Result","Difference"] as name}
            <button aria-pressed={layer===name} disabled={busy || editing || name!=="Source" && !p}
              title={name!=="Source" && !p?"Choose Preview first":name}
              onclick={()=>showLayer(name)}>{name}</button>
          {/each}
        </div>
        {#if layer==="Difference"}
          <select aria-label="Difference baseline" title="Subtract from Result" bind:value={relative}>
            <option value="original">− Original</option><option value="source">− Source</option>
          </select>
        {/if}
        <div class="edit-tools">
          {#if !maf}
            <button aria-label="Undo" title={"Undo in "+layer+" (Ctrl+Z)"} disabled={busy || editing || !canUndo} onclick={()=>moveHistory(false)}><i class="undo"></i></button>
            <button aria-label="Redo" title={"Redo in "+layer+" (Ctrl+Y)"} disabled={busy || editing || !canRedo} onclick={()=>moveHistory(true)}><i style="--icon:url(/icons/redo.svg)"></i></button>
          {/if}
          <button aria-label="Copy" title="Copy selection (Ctrl+C)" disabled={busy || editing || !selected.length} onclick={()=>copy(false)}><i style="--icon:url(/icons/copy.svg)"></i></button>
          <button aria-label="Copy table" title="Copy table with axes (Ctrl+Shift+C)" disabled={busy || editing} onclick={()=>copy(true)}><i style="--icon:url(/icons/copy-table.svg)"></i></button>
          {#if !maf}<button aria-label="Paste" title="Paste (Ctrl+V)" disabled={busy || !editable || editing} onclick={()=>paste()}><i style="--icon:url(/icons/paste.svg)"></i></button>{/if}
        </div>
        {#if editable}
          <StepButtons {view} disabled={editing || busy || !selected.length}
            hint={!selected.length?"Select cells to adjust":editing?"Finish editing the cell first":undefined}
            onstep={amount=>adjust("increment",amount)}/>
        {/if}
        {#if surfaceActive}
          <span id={plotId+"-plot"} hidden>Plot</span>
          <span id={plotId+"-slice"} hidden>Slice</span>
        {/if}
        {#if grid && volts}
          <span class="axis-units" title={voltageLabel+" · "+fmt(volts[0])+"–"+fmt(volts[255])+" V"}>
            {voltageLabel} · <span class="voltage-range">{fmt(volts[0])}–<span>{fmt(volts[255])} V</span></span>
          </span>
        {:else if grid && folded}
          <span class="axis-units" title={axisUnits}>Table breakpoints{axisUnits?" · "+axisUnits:""}</span>
        {:else if grid && axisUnits}
          <span class="axis-units" title={axisUnits}>{axisUnits}</span>
        {/if}
        <select aria-label="Plot" aria-labelledby={surfaceActive?plotId+"-plot "+plotId+"-slice":undefined}
          title="Plot · Choose a view or inspect a row or column" disabled={editing} bind:value={()=>plot,choosePlot}>
          {#if p && layer!=="Difference"}<option value="Split">Split view</option>{/if}
          {#if maf}
            <option value="Transfer">Transfer curve</option>
            <option value="Linear">256 × 1</option><option value="Folded">16 × 16</option>
          {/if}
          <option>Grid</option><option value="Overview">Heatmap overview</option><option>Row</option>
          {#if height>1}<option>Column</option><option>Surface</option>{/if}
        </select>
      </div>
      {#if grid}
        <div class="panes" class:split style:--grid-height={(gridRows.length+1)*3+"em"} style:--grid-width={(gridWidth+1)*5.2+"em"}>
        {#snippet referenceGrid(otherName:string,alternate:number[])}
          {@const otherVolts=!maf?undefined:layer==="Source"?p?.volts:(transfer||pasteValues)?transferVolts:destination?.volts}
          {@const otherCols=otherVolts?.length?otherVolts.slice(0,width):layer==="Source"?p!.x:axis.map(c=>c.real)}
          {@const otherRows=height===1?[0]:otherVolts?.length?otherVolts.filter((_,i)=>i%width===0):layer==="Source"?p!.y:view.y.map(c=>c.real)}
          {@const peer={name:otherName,values:alternate,cols:otherCols,rows:otherRows}}
          <div class="peer">
            <button disabled={busy||editing} title="Switch to this layer" onclick={()=>showLayer(otherName)}
              onkeydown={e=>{if(menuKey(e))context(e,cursor,peer);}} oncontextmenu={e=>context(e,cursor,peer)}>{otherName} · View</button>
            <div class="scroll reference" class:compact bind:this={reference} use:protectGridEdges={otherCols} onscroll={e=>scrollPair(e.currentTarget,viewport)}>
              <table aria-label={otherName+" reference"}>
                <thead><tr><th scope="col" title={maf?"V":axisUnits}>{maf?"V":""}</th>
                  {#each headers(otherCols) as text,i}<th class:crosshair={cursorCol===i} title={String(otherCols[i])}>{text}</th>{/each}
                </tr></thead>
                <tbody>
                  {#each headers(otherRows) as text,r}
                    <tr><th class:crosshair={height>1 && cursorRow===r} title={height===1?"":String(otherRows[r])}>{height===1?"":text}</th>
                      {#each otherCols as _,c}
                        {@const i=r*width+c}
                        <td aria-selected={marks.has(i)} style={colors?heat(alternate[i],low,high,paletteName):""}
                          oncontextmenu={e=>context(e,i,peer)} title={alternate[i]+" "+displayUnit}
                          onpointerdown={e=>{if(e.button===2)e.preventDefault();else if(!busy && !editing && e.button===0)select(i,e.shiftKey,e.ctrlKey||e.metaKey);}}>
                          {valueLabel(alternate[i])}
                        </td>
                      {/each}
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          </div>
        {/snippet}
        {#if split && alternate && layer!=="Source"}{@render referenceGrid("Source",alternate)}{/if}
        <div class="peer">
        {#if split}<strong>{layer} · Active</strong>{/if}
        <div class="scroll" class:compact class:overview bind:this={viewport} use:protectGridEdges={gridCols}
          onwheel={e=>{if(e.ctrlKey && !editing && !overview){e.preventDefault();zoomTools.change(e.deltaY<0?1:-1);}}} onscroll={e=>scrollPair(e.currentTarget,reference)}>
          <table role="grid" aria-label={layer} aria-readonly={!editable} class:anomalies={issues.length>0}
            onkeydown={navigate} oncopy={e=>copy(false,e)} onpaste={e=>paste(e)}>
            <thead><tr><th scope="col" title={volts?"V":axisUnits}>{volts?"V":""}</th>
              {#each gridCols as value,c}<th class:crosshair={cursor%gridWidth===c} title={String(value)}>{colNames[c]}</th>{/each}
            </tr></thead>
            <tbody>
              {#each gridRows as value,r}
                <tr><th class:crosshair={gridRows.length>1 && Math.floor(cursor/gridWidth)===r}
                  title={gridRows.length===1?"":String(value)}>{gridRows.length===1?"":rowNames[r]}</th>
                  {#each gridCols as _,c}
                    {@const i=r*gridWidth+c}
                    {@const changed=editable && shown[i]!==baseline[i]}
                    {@const limit=limitMap.get(i)}
                    {@const marked=flagged.has(i)}
                    {@const detail=limit?"Limited · Requested "+limit.requested+" → Stored "+limit.stored+" "+displayUnit:shown[i]+" "+displayUnit}
                    <svelte:element this={"td"} role="gridcell" style={colors||overview?(layer==="Difference"?delta.style(shown[i]):heat(shown[i],low,high,paletteName)):""}
                      class:changed data-change={changed?(shown[i]>baseline[i]?"increase":"decrease"):undefined}
                      data-testid={"analysis-"+i} class:limited-cell={!!limit} class:flagged={marked} aria-selected={marks.has(i)}
                      aria-describedby={marked?"studio-flag-reason":undefined}
                      title={marked?detail+" · "+flagReason:detail} tabindex={cursor===i?0:-1}
                      oncontextmenu={e=>context(e,i)}
                      onpointerdown={e=>{if(e.button===2 && e.target!==input)e.preventDefault();else if(!busy && !editing && e.button===0)select(i,e.shiftKey,e.ctrlKey||e.metaKey);}}
                      onpointerenter={e=>{if(!busy && !editing && e.buttons===1)select(i,true);}}
                      ondblclick={()=>begin()}>
                      {#if overview}<span class="map-value">{labels[i]}</span>{:else}{labels[i]}{/if}{#if editing && cursor===i}
                        <input bind:this={input} class="cell-editor" class:end={c>=width/2}
                          aria-label="Local cell" bind:value={draft} oninput={()=>draftTouched=true}
                          onblur={()=>{if(editing)edit();}}/>
                      {/if}
                    </svelte:element>
                  {/each}
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        </div>
        {#if split && alternate && layer==="Source"}{@render referenceGrid("Result",alternate)}{/if}
        </div>
      {:else if plot==="Transfer" && maf}
        <TransferPlot values={shown} requested={requestedFlow} limited={limitMap} name={requestedFlow?"Stored":layer} unit={displayUnit} other={layer==="Result"?compared:layer==="Source"?p?.values:undefined}
          otherVolts={layer==="Source"?p?.volts:relative==="source"&&(transfer||pasteValues)?transferVolts:destination?.volts}
          label={layer==="Result"?(relative==="source"?"Source":"Original"):"Result"} at={cursor} {volts} select={select}/>
      {:else if surfaceActive}
        <Surface {paletteName} view={graph} studioPlot={plot} sliceView={graphFor} position={{row:cursorRow,col:cursorCol}} onselect={point}/>
      {:else}
        <Curve view={graph} position={{row:0,col:plot==="Row"?cursorCol:cursorRow}}
          onselect={p=>select(plot==="Row"?cursorRow*width+(p.col??0):(p.col??0)*width+cursorCol)}/>
      {/if}
      <span hidden id="studio-flag-reason">{flagReason}</span>
      <div class="line readout">
        <span class="point">{folded?"Point ":""}{cursor+1} / {shown.length}</span>
        {#if folded}
          <span class="sample-voltage" title={voltageLabel}>{fmt(folded[cursor])} V</span>
        {/if}
        <strong title={shown[cursor]+" "+displayUnit}>{readout(cursor)} {displayUnit}</strong>
        {#if grid && flagged.has(cursor)}<span class="flag-label" title={flagReason}>{flagLabel}</span>{/if}
        <StudioZoom bind:this={zoomTools} viewport={overview?undefined:viewport} {reference} {layer} {font}
          fitLimit={gridFitLimit} content={[labels,gridCols,gridRows,split?alternate:null]}/>
      </div>
    </div>

    <fieldset bind:this={panel} class="options" hidden={!options} disabled={busy} oninput={e=>{if(maf && e.target!==catalogInput && !(e.target instanceof HTMLSelectElement))reset();}}>
      {#if maf && layer!=="Difference"}
        {#if edits || customAxes}
          <p class="caution">Scaling uses the table in the editor. Applying it closes Studio and discards your local edits.</p>
        {/if}
        <div class="destination">
          <h2>Destination <span>{width} × {height}</span></h2>
          <span class="destination-name">{view.table}</span>
          {#if externalFlow && !destination?.flow_unit}
            <label>Destination flow unit
              <select value={manualUnit} onchange={e=>{manualUnit=e.currentTarget.value;reset();}}>
                <option value="">Choose for {view.unit || "unspecified unit"}…</option>
                <option>kg/hr</option><option>g/s</option>
              </select>
            </label>
          {/if}
          {#if needUnit}<span>Choose the destination flow unit before preview.</span>
          {:else}
            <span>Source {externalFlow?"kg/hr":targetUnit || view.unit || "table units"} → target {targetUnit || view.unit || "table units"}</span>
            {#if externalFlow && targetUnit==="g/s" && p}<span>Both preview layers use g/s.</span>{/if}
          {/if}
          {#if destination}
            {@const mode=destination.mode}
            {#if mode.status && error!==mode.status && !p?.warnings.includes(mode.status)}
              <span class:caution={mode.mismatch}>{mode.status}</span>
            {/if}
            {#if mode.index!==null && onOpenMode}
              <button onclick={()=>leave(false,mode.index!)}>Open MAF Mode Table</button>
            {/if}
          {/if}
        </div>
        <label>Transfer source
          <select value={source} onchange={e=>useTransfer(e.currentTarget.value)}>
            <option value="current">Current table</option>
            <option value="paste">Paste 256 values</option>
            {#each transfers as item}<option value={"record:"+item.id}>{item.display_name}</option>{/each}
          </select>
        </label>
        <div role="group" aria-label="Tube geometry">
          <label class="inline">Inside diameter unit<select value={unit} onchange={e=>changeUnit(e.currentTarget)}>{#each ["in","mm","cm","m"] as u}<option>{u}</option>{/each}</select></label>
          <div class="pair">
            <label>Source<input bind:value={from} oninput={()=>sourceEdited=true} inputmode="decimal"/></label>
            <label>Target<input bind:value={to} oninput={()=>targetEdited=true} inputmode="decimal"/></label>
          </div>
          <div class="pair">
            {#if flowRatio}<p>Diameter ratio ×{flowRatio.diameter}</p>{/if}
            <p>Area ratio {ratio(from,to,true)}</p>
          </div>
        </div>
        {#if source==="paste"}
          <label>Flow in kg/hr<textarea rows="3" bind:value={pasted}></textarea></label>
          <p class:failed={!!count && !pasteValues}>{count} of 256 · {pasteValues?"Ready":count===256?"Check numeric values":"Enter 256 flow values to replace the source shown."}</p>
        {/if}
        <input hidden bind:this={catalogInput} aria-label="Open transfer catalog" type="file" accept=".json" onchange={e=>load(e.currentTarget)}/>
        <div class="pair">
          <button onclick={()=>catalogInput?.click()}>Open catalog…</button>
          <button aria-label="MAF Transfer Functions…" title="MAF Transfer Functions" onclick={()=>managing=true}>Manage transfers…</button>
        </div>
      {/if}
      {#if p && layer!=="Source"}
        <div class="comparison-values" role="group" aria-label="Cell comparison">
          <h2>Cell comparison <span>{height===1?"Point "+(cursor+1):"Row "+(cursorRow+1)+" · Col "+(cursorCol+1)}</span></h2>
          <dl>
            <dt>Original</dt><dd>{valueLabel(original[cursor])}</dd>
            <dt>Source</dt><dd>{valueLabel(sourceValues[cursor])}</dd>
            {#if selectedLimit}<dt class="caution">Requested</dt><dd class="caution">{maf?fixedEven(selectedLimit.requested,decimals):fmt(selectedLimit.requested)}</dd>{/if}
            <dt>{selectedLimit?"Stored":"Result"}</dt><dd>{valueLabel(p.values[cursor])}</dd>
            <dt>Change from {compareSource?"source":"original"}</dt>
            <dd>{changeAtCursor>0?"+":""}{valueLabel(changeAtCursor)}</dd>
          </dl>
          <button class="full" disabled={editing} onclick={()=>showLayer(inResult?"Difference":"Result")}>
            {inResult?"View differences":"Back to result"}
          </button>
        </div>
      {/if}
      {#if layer==="Difference"}
        <p class="hint">Select a cell to compare values. Use the baseline menu above the grid to change what you subtract.</p>
      {:else if maf}
        <details open>
          <summary>Electrical <span>{preset} · {ratio(pullup,series)}</span></summary>
          <label class="inline">ECU preset
            <select value={preset} onchange={e=>setPreset(e.currentTarget.value)}>
              <option>MS41</option><option>MS43</option><option>Custom</option>
            </select>
          </label>
          <div class="pair">
            <label>Pull-up (Ω)<input bind:value={pullup} disabled={preset!=="Custom"} inputmode="decimal"/></label>
            <label>Series (Ω)<input bind:value={series} inputmode="decimal"/></label>
          </div>
          <p>Voltage ratio {ratio(pullup,series)}</p>
        </details>
        <h2>Output</h2>
        <label class="inline">Flow multiplier<input bind:value={multiplier} inputmode="decimal"/></label>
        {#if flowRatio}<p>Flow change {flowRatio.change}% before electrical correction and clipping</p>{/if}
        <label><input type="checkbox" bind:checked={floor}/> Set negative flow to zero</label>
      {:else}
        {#if operation==="resample"}
          <h2>Source region</h2>
          <p>{area?"Source · "+area:"Full source · "+width+" × "+height}</p>
          {#if layer==="Source"}
            <p>Drag over the data to keep or detect the filled area automatically.</p>
            <div class="pair">
              <button disabled={editing || !selected.length} onclick={capture}>Use Region</button>
              <button disabled={editing} onclick={padding}>Detect Padding</button>
            </div>
            {#if region.length}
              <button class="full" onclick={()=>useRegion([],true)}>Use full source</button>
            {/if}
          {:else}
            <button class="full" disabled={editing} onclick={()=>showLayer("Source")}>Change source region</button>
          {/if}
          <h2>Target breakpoints</h2>
          {#if !canExpandX && !canExpandY}
            <p>These breakpoints are fixed. Preview uses the original grid.</p>
          {:else}
            <p>{singleAxis?"The fixed axis keeps its original breakpoints.":"Expand to space points evenly, or edit the values below and preview."}</p>
            <button class="full" disabled={locked || editing} onclick={()=>calculate(true)}>{singleAxis?"Expand "+singleAxis+" to Full Grid":"Expand to Full Grid"}</button>
          {/if}
          <label>Target X · {width} points {xUnit?"("+xUnit+")":""}
            <textarea rows="3" readonly={!axis[0].editable} bind:value={x}></textarea>
          </label>
          {#if height>1}
            <label>Target Y · {height} points {view.y_unit?"("+view.y_unit+")":""}
              <textarea rows="3" readonly={!view.y[0].editable} bind:value={y}></textarea>
            </label>
          {/if}
          {#if axesDraft}<button class="full" onclick={()=>{x=reviewedX;y=reviewedY;error="";}}>Restore axes</button>{/if}
          <div class="pair">
            <label>Interpolation<select value={method} onchange={e=>setting(e.currentTarget,method,v=>method=v)}>
              <option value="">{height===1?"Linear":"Bilinear"}</option><option value="pchip">PCHIP</option>
            </select></label>
            <label>Outside range<select value={boundary} onchange={e=>setting(e.currentTarget,boundary,v=>boundary=v)}>
              <option value="hold">Hold boundary</option><option value="linear">Linear</option>
              {#if height>1}<option value="trend">Local trend</option><option value="global_trend">Global trend</option>{/if}
              <option value="disallow">Disallow</option>
            </select></label>
          </div>
        {/if}

        <h2>{editable?"Edit "+layer.toLowerCase():"Selection"} <span>{selected.length} selected</span></h2>
        {#if !editable}
          <p>{overview?"Choose Grid to inspect the numbers or edit cells.":"This table is read-only."}</p>
        {:else if !selected.length}
          <p>Click a cell or drag a range to enable adjustments.</p>
        {:else}
          <p>Type to edit. Shift extends the selection. Ctrl toggles cells.</p>
        {/if}
        <div class="pair selection">
          {#if editable}
            <button disabled={editing || busy || !selected.length} title={selected.length?"Set selected cells to a value":"Select cells to edit"}
              onclick={()=>adjustTools?.setValue()}><i style="--icon:url(/icons/set-value.svg)"></i>Set value…</button>
            <button aria-label="Adjust" aria-haspopup="menu" disabled={editing || busy || !selected.length}
              title={selected.length?"Adjust selected cells":"Select cells to adjust"} onclick={e=>adjustTools?.open(e.currentTarget)}><i style="--icon:url(/icons/adjust.svg)"></i>Adjust ▾</button>
          {/if}
          <button disabled={!selected.length || editing || selected.length===shown.length} onclick={()=>setSelection(expand(selected,width,height))}>
            <i style="--icon:url(/icons/grow-selection.svg)"></i>Grow selection</button>
          <button disabled={!selected.length || editing} onclick={()=>{setSelection([]);focusCell();}}>
            <i style="--icon:url(/icons/clear-selection.svg)"></i>Clear selection</button>
        </div>
        <h2>Check values</h2>
        <div class="tools">
          <button disabled={editing} onclick={()=>analyze("detect")}>Find anomalies</button>
          <button bind:this={repairButton} disabled={!editable || editing || !selected.length} onclick={()=>analyze("repair")}>Repair selection</button>
          <button bind:this={smoothButton} disabled={!editable || editing} onclick={()=>{smoothConfirm.showModal();smoothConfirm.querySelector("button")?.focus();}}>Smooth {height===1?"curve":"table"}</button>
        </div>
        {#if locations.length}
          <div class="line flags">
            <span class="caution">{flagSummary(locations.length,shown.length,issues.length?"suspect":"extrapolated")}</span>
            <button disabled={editing} aria-label="Previous marked point" onclick={()=>goToMark(-1)}>‹</button>
            <button disabled={editing} aria-label="Next marked point" onclick={()=>goToMark(1)}>›</button>
          </div>
        {/if}
        <h2>Working copy</h2>
        {#if p && operation==="edit"}
          <button class="full" disabled={!p.changed || editing} onclick={()=>p && record(p.values,resultLimits)}>Use result as source</button>
        {/if}
        <button class="full" disabled={editing} onclick={()=>leave(true)}><i class="refresh"></i> Reload Source</button>
      {/if}
    </fieldset>
  </div>
  <div class="feedback">
    <div class="target" id="studio-target" class:preview={!!p} title={view.table+" — "+view.name}>
      {p?"Result →":"Target ·"} <b dir="rtl"><bdi>{view.table}</bdi></b>
      <div dir="rtl"><bdi>{view.name}</bdi></div>
    </div>
    {#if error}<div role="alert" class="failed">{error}</div>{/if}
    <div role="status">
      {#if busy}Working…
      {:else if locked}Read-only table
      {:else if p}
        {@const count=p.changed-p.axes_changed}
        <strong>{axesDraft?"Previous result":result?.can_undo?"Edited result":"Preview"}</strong>
        <button class="jump" disabled={editing || !count} title="Next changed cell" onclick={()=>visit(p!.changed_cells,"Changed")}>{count} {count===1?"cell":"cells"}</button>
        · {p.axes_changed} {p.axes_changed===1?"breakpoint":"breakpoints"} ·
        <button class="jump" disabled={editing || !p.rounded_cells.length} title="Next cell rounded at preview" onclick={()=>visit(p!.rounded_cells,"Rounded")}>{p.rounded_cells.length} rounded at preview</button>
        {#if p.rounded>p.rounded_cells.length} · {p.rounded-p.rounded_cells.length} rounded breakpoints{/if}
        {#if operation==="resample"} · <button class="jump" class:caution={p.marked.length>0} disabled={editing || !p.marked.length} title="Next extrapolated cell" onclick={()=>visit(p!.marked,"Extrapolated")}>{flagSummary(p.marked.length,p.values.length,"extrapolated")}</button>{/if}
        {#if axesDraft}<span class="caution">Target axes changed. Replace the result or restore the reviewed axes.</span>
        {:else if layer==="Source" && !maf}<span class="caution">Editing Source clears Result. Apply uses Result.</span>
        {:else if p.blocked}<span class="caution">Preview only · {p.blocked}</span>
        {:else if !p.changed} · Matches the table
        {:else} · Apply before saving (Ctrl+S){/if}
      {:else if maf}Choose the transfer and target diameter, then preview the new flow.
      {:else if edits}<strong>Local draft</strong>{edits} {edits===1?"cell":"cells"} edited · Preview and apply before saving the ROM (Ctrl+S).
      {:else if operation==="resample" && !notice}Choose the source region and target breakpoints, then preview.
      {:else if !notice}<strong>Working copy</strong>Edit cells, preview the changes, then apply to the table.{/if}
      {#if notice && !busy}<span>{notice}</span>{/if}
    </div>
    {#if activeLimits.length}
      {@const first=activeLimits[0]}
      {@const cell=selectedLimit??peakLimit??first}
      <div class="limits caution" role="status">
        <button class="jump" disabled={editing} title="Show the next limited cell" onclick={()=>visit(activeLimits.map(v=>v.index),"Limited")}>{activeLimits.length} limited</button>
        {#if maf && p}of {p.values.length} · first at {fmt(p.volts[first.index])} V · {/if}
        {maf && !selectedLimit?"Peak at point":"Point"} {cell.index+1} · Requested {maf?fixedEven(cell.requested,decimals):fmt(cell.requested)} → stored {maf?fixedEven(cell.stored,decimals):fmt(cell.stored)} {displayUnit}
        {#if maf && p}
          <button class="jump" onclick={()=>{showLayer("Result");choosePlot("Transfer");select(cell.index);}}>Compare curves</button>
          <div>Flow flattens at the limit. Review the housing, sensor, series resistor or MAF mode.</div>
        {/if}
      </div>
    {/if}
    {#each p?.warnings??[] as warning}<div class="caution">{warning}</div>{/each}
  </div>
  <div class="actions">
    {#if p}<label class="link"><input type="checkbox" checked={linkedSelection} disabled={split}
      onchange={e=>{linked=e.currentTarget.checked;if(linked)setSelection(selected);}}/> Link selection</label>{/if}
    <button disabled={busy} onclick={()=>leave()}>{applied && !maf?"Close":"Cancel"}</button>
    {#if !p}
      <button class="primary" disabled={busy || editing || locked || needUnit} onclick={()=>calculate()}>Preview</button>
    {:else if axesDraft || result?.can_undo}
      <button class:primary={axesDraft} title="Recalculate from Source and replace edits to Result"
        disabled={busy || editing || locked} onclick={()=>calculate()}>Replace result</button>
    {/if}
    <button title={!p?"Preview the working copy first":axesDraft?"Preview the new axes or restore the reviewed ones":"Apply Result as one editor Undo step"} class:primary={p && !axesDraft} disabled={busy || editing || axesDraft || locked || !p || !!p.blocked || maf && !p.changed}
      aria-describedby="studio-target" onclick={apply}>Apply to table</button>
  </div>
  <GridMenu bind:this={cellMenu} label="Studio cell commands" back={focusCell}/>
  {#if editable}<StudioAdjust bind:this={adjustTools} {adjust} {adjustOperand}/>{/if}
</dialog>

<dialog class="discard" bind:this={smoothConfirm} aria-labelledby="smooth-title">
  <h2 id="smooth-title">Smooth entire {height===1?"curve":"table"}</h2>
  <label>Strength · {strength}%<input aria-label="Smoothing strength" type="range" min="0" max="100" step="1" bind:value={strength}/></label>
  <p>This affects all of {layer}. Check the proposed values before updating your working copy.</p>
  <div class="actions">
    <button onclick={()=>smoothConfirm.close()}>Cancel</button>
    <button class="primary" onclick={()=>{smoothConfirm.close();void analyze("smooth");}}>Review smoothing</button>
  </div>
</dialog>

<TransferImport bind:this={importReview}/>
{#if proposal}
  <StudioReview {proposal} {layer} clearsResult={layer==="Source" && !!result} before={{values:shown,x:cols,y:height===1?[]:rows}}
    initialCursor={cursor} {font} {decimals} {axisUnits} unit={view.unit} {colors} {paletteName} {light} done={finishReview}/>
{/if}

<dialog class="discard" bind:this={discard} aria-label={discardReason==="setting"?"Discard edited result?":"Discard local Map Studio work?"}>
  <p>{discardReason==="setting"?"Continuing will discard your edits to Result. Keep editing to return without losing them.":
      discardReason==="reload"?"Reloading discards local edits, the result and local history.":
      "Close Map Studio and discard local edits and the unapplied result?"}</p>
  <div class="actions">
    <button onclick={()=>discard.close()}>Keep editing</button>
    <button class="destructive" onclick={()=>{discard.close();discardAction();}}>{discardReason==="setting"?"Discard result":"Discard local work"}</button>
  </div>
</dialog>

{#if managing}
  <MafTransfers bind:this={manager} initial={catalogLoaded?transfers:undefined} {paletteName} onSave={saved} onClose={()=>managing=false}/>
{/if}

<style>
  /* Scale the grid with available height on wide monitors, plus room for the tools. */
  dialog {padding:0;width:max(112em,calc(130dvh + 25em));max-width:98vw;height:96dvh;max-height:96dvh;overflow:hidden}
  dialog[open] {display:grid;grid-template-rows:auto minmax(0,1fr) auto auto;grid-template-columns:minmax(0,1fr)}
  dialog.expanded {width:100vw;max-width:100vw;height:100dvh;max-height:100dvh;border-radius:0}
  dialog.discard {display:revert;max-width:min(90vw,32em);height:auto;padding:var(--space-4);overflow:auto}
  dialog.discard:not([open]) {display:none}
  header {gap:var(--space-2);padding:var(--space-2) var(--space-3)}
  h1 {flex:none;font-size:1.35em;font-weight:600}
  .identity {flex:1;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;padding-left:var(--space-2);font-size:1.1em;color:var(--dim)}
  button,select {min-height:var(--control-sm)}
  .toggle {flex:none;width:max(var(--control-sm),2.3em);height:2.3em;padding:0}
  .tasks {display:flex;gap:var(--space-1);margin-right:var(--space-2)}
  .tasks button {height:2.3em;white-space:nowrap;padding:0 var(--space-3)}
  .tasks button[aria-pressed=true]{box-shadow:inset 0 -2px var(--focus)}
  .work {display:grid;grid-template-columns:minmax(0,1fr) clamp(20em,25%,25em);min-height:0;min-width:0}
  .work.wide {grid-template-columns:minmax(0,1fr)}
  .options {container:studio-options / inline-size;grid-column:2;grid-row:1;border:0;min-width:0;min-height:0;margin:0;padding:var(--space-4);background:var(--bg);overflow:auto;scrollbar-width:thin}
  h2 {display:flex;align-items:center;justify-content:space-between;gap:var(--space-1);background:none;font-size:1.14em;font-weight:600;color:var(--text);padding:0;margin:0 0 var(--space-2)}
  dl {display:grid;grid-template-columns:1fr auto;gap:var(--space-1);margin:0 0 var(--space-3)}
  dt {color:var(--dim)}
  dd {font-family:var(--mono);font-variant-numeric:tabular-nums;text-align:right}
  h2 span,summary span {font-size:.88em;color:var(--dim);font-weight:400}
  .options>h2:not(:first-child),.comparison-values:not(:first-child),details {margin-top:var(--space-6)}
  summary {min-height:var(--control-sm);font-size:1.14em;font-weight:600;padding-block:var(--space-1)}
  summary span {font-family:var(--mono)}
  details[open] summary span {display:none}
  .options p,.destination {margin:0 0 var(--space-2);color:var(--dim);line-height:1.45}
  .options .hint {font-size:.95em;margin:var(--space-2) 0 0}
  .options button {padding:var(--space-1);min-height:max(var(--control-sm),2.35em);white-space:normal}
  .options .full {width:100%}
  .full + .full,.pair + .full {margin-top:8px}
  .tools,.pair {display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:8px}
  @container studio-options (width < 20em) {
    .pair.selection {grid-template-columns:minmax(0,1fr)}
  }
  .tools button:last-child {grid-column:1/-1}
  label {margin:var(--space-2) 0;color:var(--dim)}
  label:has(input[type=checkbox]) {display:flex;align-items:center;gap:var(--space-1);min-height:var(--control-sm)}
  .options :is(input[inputmode=decimal],select) {min-height:var(--control-sm)}
  input:not([type=checkbox],[hidden]),textarea,label select {
    display:block;width:100%;min-width:0;padding:var(--space-1);margin:var(--space-1) 0 0;background:var(--control);
    border:1px solid var(--line);border-radius:4px;color:var(--text);font:inherit;
  }
  .options .inline {display:grid;align-items:center;grid-template-columns:1.3fr 1fr;gap:8px}
  .options .inline :is(input,select){margin-top:0}
  .options .pair label {margin:0 0 var(--space-2)}
  textarea,input:not([type=file]) {font-family:var(--mono)}
  textarea:read-only {background:var(--panel);color:var(--dim)}
  .destination {display:grid;grid-template-columns:minmax(0,1fr);gap:var(--space-1)}
  .destination h2 {margin-bottom:0;flex-wrap:wrap}
  .destination h2 span {font-family:var(--mono);font-variant-numeric:tabular-nums;white-space:nowrap}
  .destination-name {color:var(--text);overflow-wrap:anywhere}
  .review {display:grid;grid-template-columns:minmax(0,1fr);grid-template-rows:auto minmax(0,1fr) auto;min-width:0;min-height:0;max-height:none;padding:0 12px;container:review / inline-size}
  .line,.actions {display:flex;align-items:center;gap:8px;padding-block:8px}
  .line.bar {white-space:nowrap;overflow:auto;scrollbar-width:thin}
  .line.bar.withSteps {flex-wrap:wrap;row-gap:4px}
  .line select {min-width:0;max-width:100%;padding-inline:var(--space-1)}
  .axis-units {margin-left:auto;white-space:pre;color:var(--dim);overflow:hidden;text-overflow:ellipsis}
  .voltage-range {font-family:var(--mono);font-variant-numeric:tabular-nums}
  .bar select:last-child {margin-left:auto;min-width:6em}
  .axis-units + select:last-child {margin-left:4px;flex:none}
  .layers,.edit-tools {display:flex;gap:4px}
  .layers button {height:2.4em;border:none;border-radius:0;border-bottom:2px solid transparent;background:transparent;color:var(--dim)}
  .layers button:disabled {color:color-mix(in srgb,var(--dim) 72%,var(--panel))}
  .layers button[aria-pressed=true] {color:var(--text);border-bottom-color:var(--accent)}
  .layers button:enabled:hover {background:var(--control)}
  .edit-tools {padding-inline:var(--space-2)}
  .edit-tools button {height:2.2em;width:2.35em;min-width:var(--control-sm);padding:0}
  .edit-tools button:disabled {border-color:transparent;opacity:.65}
  .panes {display:flex;gap:var(--space-2);min-width:0;min-height:0}
  .peer {flex:1;min-width:0;min-height:0;display:flex;flex-direction:column;gap:4px}
  .peer>strong,.peer>button {flex:none;height:max(var(--control-sm),2em);padding-block:0;display:grid;place-items:center}
  .peer>strong {color:var(--focus)}
  .panes.split table :global(td),.panes.split th {height:1.32em;padding-inline:.12em;line-height:1.12}
  .reference td {cursor:crosshair}
  .scroll {scroll-padding:2em 0 0 4em;background:var(--bg);border:1px solid var(--line)}
  table {border-spacing:0;margin-inline:auto;width:min(100% - 1px,var(--grid-width));height:min(100% - 1px,var(--grid-height))}
  /* Let nowrap size the first column to the widest row label. Only data columns stretch. */
  th:first-child {min-width:0;width:1px}
  table input.cell-editor {
    inset:0 auto auto 0;z-index:3;margin:0;padding:0 2px;font-size:max(1em,.85rem);
    width:9ch;min-width:100%;height:100%;min-height:1.6em;border:2px solid var(--focus);
  }
  table input.cell-editor.end {left:auto;right:0}
  tr:last-child input.cell-editor {top:auto;bottom:0}
  table :global(td),th {min-width:2.8em;height:1.9em;white-space:nowrap;padding:0 .23em;border:solid var(--bg);border-width:0 1px 1px 0}
  th {font-size:max(10px,.88em)}
  .overview table {table-layout:fixed;width:100%;height:100%}
  .overview thead,.overview tbody th {display:none}
  .overview table :global(td) {padding:0;min-width:0;height:auto}
  .map-value {position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%)}
  /* Use the cell's contrast-aware ink. The right edge belongs to edit marks. */
  table :global(tr:not([data-cropped]) td.flagged:not([data-cropped],:has(input)))::after {content:""}
  table :global(td.flagged)::after {
    position:absolute;pointer-events:none;
    top:clamp(0px,25% - .4em,4px);left:clamp(0px,12% - .3em,4px);
    width:min(4px,.3em,25%);aspect-ratio:1;max-height:30%;border-radius:50%;background:currentColor;
  }
  table.anomalies :global(td.flagged)::after {
    width:min(6px,.4em,30%);border-radius:0;clip-path:polygon(50% 0,100% 50%,50% 100%,0 50%);
  }
  .flags button {flex:none;min-width:var(--control-sm)}
  .flags span {margin-right:auto;font-variant-numeric:tabular-nums}
  @container studio-options (width < 16em) {
    .options .tools {grid-template-columns:minmax(0,1fr)}
    .line.flags {display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:var(--space-1)}
    .flags span {grid-column:1/-1}
  }
  .flag-label {flex:1 1 0;min-width:0;overflow:hidden;text-overflow:ellipsis;color:var(--warn);font-family:var(--ui)}
  table :global(td:focus-visible) {outline:2px solid white;box-shadow:inset 0 0 0 4px #17191d;outline-offset:-3px}
  .readout {font:1em var(--mono);font-variant-numeric:tabular-nums;color:var(--dim);white-space:nowrap}
  .sample-voltage {padding-inline:var(--space-2);border-inline:1px solid var(--line);color:var(--text)}
  .readout strong {min-width:0;overflow:hidden;text-overflow:ellipsis;color:var(--text)}
  table :global(td.limited-cell) {outline:2px solid var(--warn);outline-offset:-2px;box-shadow:inset 0 0 0 3px #29200e}
  .jump {display:inline;min-height:0;height:auto;border:0;background:none;color:inherit;padding:2px 1px;text-decoration:underline;text-underline-offset:2px}
  .jump:disabled {opacity:1;text-decoration:none;cursor:default}
  .jump:enabled:hover {background:var(--surface);color:var(--text)}
  .limits {line-height:1.4;font-variant-numeric:tabular-nums}
  .limits .jump {font-weight:600}
  .feedback {padding:var(--space-2) var(--space-3);max-height:15dvh;overflow:auto;user-select:text}
  .target {display:none;gap:var(--space-2);white-space:nowrap;align-items:baseline}
  .target.preview {display:flex}
  .target b,.target div {overflow:hidden;text-overflow:ellipsis;text-align:left}
  .target b {max-width:65%}
  .target div {flex:1;color:var(--dim)}
  .feedback strong,.feedback span {margin-right:8px}
  .feedback span {margin-left:8px}
  .feedback:has(.failed) [role=status] {display:none}
  .feedback [role=status] {color:var(--dim)}
  .feedback strong {color:var(--text)}
  .feedback .caution,.options .caution {color:var(--warn)}
  .actions {justify-content:flex-end;background:var(--bar);padding:var(--space-2) var(--space-3);margin:0;flex-wrap:nowrap}
  .discard .actions {flex-wrap:wrap;margin-top:var(--space-3);background:transparent;padding:0}
  .actions .link {margin:0 auto 0 0;white-space:nowrap}
  .actions button {min-width:7.5em;min-height:max(var(--control-md),2.45em);white-space:nowrap}
  .actions button:disabled {border-color:transparent}
  @container review (max-width:64em) {
    table :global(td),th {height:1.6em;padding-inline:.12em}
  }
  @container review (max-width:50em){
    .bar {gap:4px}
    .layers button {padding-inline:var(--space-1)}
  }
  @container review (max-width:35em){
    .panes.split {flex-direction:column}
    .line {gap:4px;padding-block:4px}
    .bar select {max-width:7em}
    .bar select:last-child {margin-left:0}
    .edit-tools {padding-inline:var(--space-1)}
    .edit-tools button {width:2em}
    .readout {font-size:.82em}
    .readout .point {display:none}
    .sample-voltage {padding-left:0;border-left:0}
  }
  @container review (width < 26em){
    /* Keep layers and history together, then fit both step pairs and the plot selector. */
    .line.bar {font-size:.88em;padding-block:var(--space-1);flex-wrap:wrap}
    .layers button {padding-inline:var(--space-1)}
    .edit-tools {padding-inline:0}
    .edit-tools button {width:1.9em}
  }
  .withSteps .axis-units {flex:1 1 0%;min-width:0;text-align:right}
  @media(max-width:68rem), (max-height:40rem) {
    .work {grid-template-columns:minmax(0,1fr) clamp(15em,23%,21em)}
    .options {padding:var(--space-2)}
    .tasks button {padding-inline:var(--space-2)}
    .review {padding-inline:8px}
    .options>h2:not(:first-child),.comparison-values:not(:first-child),details {margin-top:var(--space-4)}
    .pair,.tools {gap:4px}
    .actions button {min-width:auto}
  }
  @media(min-width:46rem) and (max-width:68rem){
    .work:not(.wide) {grid-template-columns:minmax(0,1fr) 18%}
    .work table :global(td),.work th {padding-inline:.04em;letter-spacing:-.05em}
  }
  @media(max-width:50rem), (max-height:32rem) {
    header {padding:var(--space-1) var(--space-2);gap:var(--space-1)}
    h1 {font-size:1.1em}
    .tasks {margin-right:0}
    .feedback,.actions {padding:4px 8px}
    .actions {overflow:auto;justify-content:safe flex-end;gap:4px}
    .actions button {padding-inline:var(--space-2);min-height:max(var(--control-sm),2em)}
    .actions .link {font-size:.87em}
  }
  @media(max-height:26rem){
    .line.bar {max-height:5.8em}
  }
  @media(max-width:42rem) {
    .work {grid-template-columns:minmax(0,1fr) clamp(10.5em,35%,15em)}
    .identity {display:none}
    .target {display:flex}
    .tasks {margin-left:auto}
    .options {padding:8px}
    .pair,.tools {grid-template-columns:minmax(0,1fr)}
    .tasks {overflow:auto;scrollbar-width:thin}
    .tasks button {font-size:.91em;padding-inline:var(--space-1)}
    .review {padding-inline:4px}
    h2 {flex-wrap:wrap}
    h1 {font-size:1em}
  }
  @media(max-width:29rem){
    .work {grid-template-columns:minmax(0,1fr);grid-template-rows:minmax(9em,1fr) minmax(5em,32%);overflow:auto}
    .options {grid-column:1;grid-row:2;border-top:1px solid var(--line)}
    .work.wide{grid-template-rows:minmax(0,1fr)}
    .pair,.tools {grid-template-columns:repeat(2,minmax(0,1fr))}
  }
</style>
