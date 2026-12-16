import type { Appearance } from "./theme";
import type { Layout } from "./layout";

export type Settings=Appearance & {layout:Layout;colors:boolean;showDetails:boolean;level:number};
export type Choice={name:string;separator?:boolean;icon?:string;hint?:string;run?:()=>void;items?:Choice[];disabled?:boolean;key?:string;checked?:boolean};
export type Command=Choice & {run:()=>void;terms?:string};

const aliases:Record<string,string>={
  "Settings…":"appearance font text size interface palette density heatmap colors",
  "Set revert point":"set table revert point checkpoint",
  "Revert table":"undo all",
  "Arrange windows…":"layout gallery templates workspace",
  "Freeform":"manual floating windows arrangement",
  "Open logger":"diagnostics record connect review replay instruments dyno afr injector dashboard",
  "Compare BINs…":"images difference bytes",
  "Pair windows":"compare side by side active table",
  "Clear overlay":"compare off",
  "Map Studio…":"analysis maf scaling extrapolate",
  "Go to Table…":"search find parameter"
};

// Read current menu actions when the palette opens. Disabled states and shortcut
// labels stay consistent with the menu, including dynamic windows and recently used files.
export function commands(menus:Record<string,Choice[]>){
  const result:Command[]=[];
  function include(group:string,items:Choice[],blocked=false){
    for(const item of items){
      const name=group+" · "+item.name;
      if(item.items)include(name,item.items,blocked||item.disabled);
      else if(item.run&&item.name!=="Commands…"){
        result.push({...item,name,run:item.run,disabled:blocked||item.disabled,terms:aliases[item.name]});
      }
    }
  }
  for(const [name,items] of Object.entries(menus))include(name,items);
  return result;
}

export function matches(commands:Command[],query:string){
  const terms=query.toLowerCase().trim().split(/\s+/);
  const exact:Command[]=[],direct:Command[]=[],related:Command[]=[];
  const action=terms.join(" ");
  for(const command of commands){
    const label=command.name.toLowerCase();
    if(label.split(" · ").at(-1)?.replace(/…$/,"")===action)exact.push(command);
    else if(terms.every(t=>label.includes(t)))direct.push(command);
    else {
      const text=[label,command.key,command.terms].join(" ").toLowerCase();
      if(terms.every(t=>text.includes(t)))related.push(command);
    }
  }
  return exact.concat(direct,related);
}
