import type { View } from "./document";

type Steps = ReturnType<typeof editSteps>;
export function editSteps(view:View,raw=false) {
  return raw
    ? {fine:1,coarse:2,resolution:1,unit:"raw",raw}
    : {fine:view.fine_increment,coarse:view.coarse_increment,resolution:view.step,unit:view.unit,raw};
}

export function stepKey({fine,coarse}:Steps,key:string,shift:boolean) {
  if(key==="+" || key==="_")return coarse ? (key==="+"?coarse:-coarse) : undefined;
  if(key!=="PageUp" && key!=="PageDown")return;
  const step=shift?coarse:fine;
  return step ? (key==="PageUp"?step:-step) : undefined;
}

export function stepHint(steps:Steps,name:"Fine"|"Coarse",direction:number) {
  const amount=name==="Fine"?steps.fine:steps.coarse;
  if(!amount)return name+" step is zero in this definition.";
  const key=(name==="Coarse"?"Shift+":"")+(direction>0?"Page Up":"Page Down");
  const action=name+(direction>0?" increase":" decrease")+" ("+key+")";
  if(steps.raw)return action+" · "+amount+(amount===1?" raw count":" raw counts");
  const unit=steps.unit && steps.unit!=="-"?" "+steps.unit:"";
  // Rust quantizes per cell. A limit or rounding can change the actual delta.
  return action+"\nRequested "+amount+unit+" · One stored count "+steps.resolution+unit+
    "\nRounds to whole counts. Moves at least one unless at a limit.";
}
