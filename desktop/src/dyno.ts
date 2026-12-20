// Display coordinates only. The engine owns the fit, units, peak values and saved data.
export type Units = "Imperial" | "Metric";
export type Point = [number,number,number];
export type Run = {
  csv_warning?:string|null;
  units:Units; order:number; max_power:[number,number]; max_torque:[number,number]; points:Point[];
};

export function rpmTicks(left:number,right:number){
  if(left===right)return [left];
  return [left,left+(right-left)/4,left+(right-left)/2,left+3*(right-left)/4,right];
}

export function indexByRpm(points:Point[],rpm:number){
  let best=0;
  for(let i=1;i<points.length;i++){
    if(Math.abs(points[i][0]-rpm)<Math.abs(points[best][0]-rpm))best=i;
  }
  return best;
}

// Keep both measurements at the same engine speed. A reference that folds back
// on itself has no unique value there, so keep its overlay and disable the delta.
export function differences(current:Point[],reference:Point[],sourceRows?:number[]){
  if(reference.length<2)return;
  const ref=reference[0][0]>reference[1][0]?reference.slice().reverse():reference;
  if(ref.some(([rpm],i)=>i>0&&rpm<=ref[i-1][0]))return;
  const result:Point[]=[];
  for(const [row,[rpm,p,t]] of current.entries()){
    let lo=0,hi=ref.length-1;
    if(rpm<ref[lo][0]||rpm>ref[hi][0])continue;
    while(hi-lo>1){
      const mid=(lo+hi)>>>1;
      if(ref[mid][0]<rpm)lo=mid;
      else hi=mid;
    }
    const a=ref[lo],b=ref[hi],k=(rpm-a[0])/(b[0]-a[0]);
    sourceRows?.push(row);
    result.push([rpm,p-((1-k)*a[1]+k*b[1]),t-((1-k)*a[2]+k*b[2])]);
  }
  return result;
}

export function line(points:Point[],column:number,x:(v:number)=>number,y:(v:number)=>number){
  const out:string[]=[];
  const add=(i:number)=>out.push(x(points[i][0]).toFixed(1)+","+y(points[i][column]).toFixed(1));
  const step=Math.ceil(points.length/1024);
  for(let i=0;i<points.length;i+=step){
    let min=i,max=i;
    for(let j=i+1;j<Math.min(points.length,i+step);j++){
      if(points[j][column]<points[min][column])min=j;
      if(points[j][column]>points[max][column])max=j;
    }
    if(!i&&min&&max)add(i);
    add(Math.min(min,max));
    if(max!==min)add(Math.max(min,max));
    if(i+step>=points.length&&Math.max(min,max)!==points.length-1)add(points.length-1);
  }
  return out.join(" ");
}
