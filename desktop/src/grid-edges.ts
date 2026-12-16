// A number clipped against the frozen label can look like a different value.
// Search the rendered headers and rows, including fractional DPI rounding.
export function protectGridEdges(area:HTMLElement, columns:number[]) {
  const table=area.querySelector("table")!;
  const headers=table.rows[0].cells;
  let masked:number[]=[];
  let clippedRows:HTMLTableRowElement[]=[];
  function edge(nodes:HTMLCollectionOf<HTMLElement>,position:number,start:"left"|"top",end:"right"|"bottom") {
    let lo=1,hi=nodes.length;
    while(lo<hi){
      const mid=(lo+hi)>>1;
      if(nodes[mid].getBoundingClientRect()[end]<=position)lo=mid+1;
      else hi=mid;
    }
    const box=nodes[lo]?.getBoundingClientRect();
    return box && box[start]<position-1 && box[end]>position+1 ? lo : 0;
  }
  function mark(col:number,hide:boolean) {
    for(const row of table.rows)row.cells[col]?.toggleAttribute("data-cropped",hide);
  }
  function refresh(){
    const next:number[]=[];
    const rows:HTMLTableRowElement[]=[];
    const corner=headers[0].getBoundingClientRect();
    const viewport=area.getBoundingClientRect();
    if(area.scrollWidth>area.clientWidth && area.clientWidth){
      const left=edge(headers,corner.right,"left","right");
      const right=edge(headers,viewport.left+area.clientLeft+area.clientWidth,"left","right");
      if(left)next.push(left);
      if(right && right!==left)next.push(right);
    }
    if(area.scrollHeight>area.clientHeight && area.clientHeight){
      const top=edge(table.rows,corner.bottom,"top","bottom");
      const bottom=edge(table.rows,viewport.top+area.clientTop+area.clientHeight,"top","bottom");
      if(top)rows.push(table.rows[top]);
      if(bottom && bottom!==top)rows.push(table.rows[bottom]);
    }
    for(const row of clippedRows)if(!rows.includes(row))row.removeAttribute("data-cropped");
    for(const row of rows)if(!clippedRows.includes(row))row.toggleAttribute("data-cropped",true);
    clippedRows=rows;
    for(const col of masked)if(!next.includes(col))mark(col,false);
    for(const col of next)if(!masked.includes(col))mark(col,true);
    masked=next;
  }
  const resize=new ResizeObserver(refresh);
  resize.observe(area);
  resize.observe(table);
  area.addEventListener("scroll",refresh);
  return {
    update(_:typeof columns){refresh();},
    destroy(){resize.disconnect();area.removeEventListener("scroll",refresh);}
  };
}
