<script lang="ts">
  import type {Gauge,Series} from "./logger";
  import {scaleLabels} from "./numeric";
  let {row,style,warning,second}:{
    row:Series;style:Gauge["style"];warning?:Gauge["threshold"];second?:Series;
  }=$props();
  const tach=$derived(style==="Tachometer");
  const vertical=$derived(style==="Vertical");
  const gauge=$derived(tach||style==="Needle");
  const level=$derived(row.fraction??0);
  const limit=$derived(warning?row.fractionOf(warning.value):undefined);
  const peak=$derived(row.max==null?undefined:row.fractionOf(row.max));
  const scale=$derived(tach&&row.high>=1000?1000:1);
  const sweep=$derived(tach?258:216);
  // Keep whole thousands on a tachometer, even with a half-step end stop.
  const thousands=$derived(tach && row.low===0 && row.high>=4000 && row.high<=9000 && row.high%500===0);
  const labels=$derived(thousands?row.high/1000:5);
  const ticks=$derived(thousands?4:5);
  const offset=$derived(warning?.value??(row.low<=0&&row.high>=0?0:(row.low+row.high)/2));
  const delta=$derived((row.value??0)-offset);
  const deviation=$derived(Math.min(.5,.5*Math.abs(delta)/Math.max(1e-12,Math.abs(row.high-offset),Math.abs(row.low-offset))));
  const turn=(fraction:number)=>"rotate("+sweep*(fraction-.5)+" 130 118)";
  const graduations=$derived.by(()=>{
    const positions=Array.from({length:Math.ceil(labels)+1},(_,i)=>Math.min(i,labels));
    const text=scaleLabels(positions.map(i=>(row.low+(row.high-row.low)*i/labels)/scale),3);
    // Long labels on a narrow scale crowd the top of the dial.
    const sparse=text.some(t=>t.length>5);
    return positions.map((at,i)=>({at,label:text[i]})).filter(({at})=>!sparse||at===0||at===labels||at===2);
  });
  const left=(i:number)=>130+Math.sin(sweep*(i/labels-.5)*Math.PI/180)*72;
  const top=(i:number)=>118-Math.cos(sweep*(i/labels-.5)*Math.PI/180)*72;
  function arc(a:number,b:number,r=101){
    const xy=(t:number)=>{
      const radians=(t-.5)*sweep*Math.PI/180;
      return (130+Math.sin(radians)*r)+" "+(118-Math.cos(radians)*r);
    };
    return "M"+xy(a)+"A"+r+" "+r+" 0 "+(sweep*(b-a)>180?1:0)+" 1 "+xy(b);
  }
</script>

<div class="instrument" class:vertical class:gauge data-style={style}>
  {#if row.quality && !(gauge && row.scaleKind==="Defined")}
    <div class="quality"><strong>{row.quality}</strong><span>{row.id} · {row.units}</span></div>
  {:else}
    {#if gauge}
      <svg class="dial" class:tach viewBox="0 0 260 198" aria-hidden="true">
        <path d={arc(0,1,110)} stroke="var(--line)" stroke-width="1"/>
        <path d={arc(0,1)} stroke="var(--track)" stroke-width="8"/>
        {#if !row.quality}<path d={arc(0,level)} stroke="var(--meter)" stroke-width="8"/>{/if}
        {#if limit!==undefined}
          <path d={arc(warning?.below?0:limit,warning?.below?limit:1,110)} stroke="var(--focus)" stroke-width="4"/>
          <path class="limit" d="M124 2h12l-6 10Z" transform={turn(limit)} fill="var(--focus)"/>
        {/if}
        {#each Array(labels*ticks+1) as _,i}
          {@const major=i%ticks===0||i===labels*ticks}
          <path transform={turn(i/(labels*ticks))} d={major?"M130 24v10":"M130 25v4"} stroke={major?"currentColor":"var(--dim)"} stroke-width={major?2:1}/>
        {/each}
        {#if peak!==undefined}
          <path d="M130 11v12" transform={turn(peak)} stroke="var(--text)" stroke-width="2.5"/>
        {/if}
        {#if !row.quality}
          <g transform={turn(level)}>
            <path d="M130 23l4 106h-8Z" fill="var(--meter)"/>
            <line x1="130" x2="130" y1="118" y2="23" stroke="var(--text)" stroke-width="1.5"/>
          </g>
          <circle cx="130" cy="118" r="9" fill="var(--control)" stroke="var(--meter)" stroke-width="3"/>
        {/if}
        {#each graduations as {at,label}}
          <text x={left(at)} y={top(at)}>{label}</text>
        {/each}
        {#if scale===1000}<text x="130" y="153" class="units">× 1,000</text>{/if}
      </svg>
    {:else if style==="Horizontal"||vertical}
      <div class="bars">
        <span>{row.format(row.low,true)}</span>
        <div class="track" style:--value={level*100+"%"}>
          {#if peak!==undefined}<div class="notch" style:--at={peak*100+"%"}></div>{/if}
          {#if limit!==undefined}<div class="notch limit" style:--at={limit*100+"%"}></div>{/if}
        </div>
        <span>{row.format(row.high,true)}</span>
      </div>
    {:else if style==="Trend"}
      <svg class="spark" viewBox="0 0 800 350" preserveAspectRatio="none" aria-hidden="true">
        <path d="M20 30H780 M20 175H780 M20 320H780" stroke="var(--line)" stroke-dasharray="6 6" stroke-width="2"/>
        {#if limit!==undefined}<path class="limit" d={"M20 "+(320-290*limit)+"H780"} stroke="var(--focus)" stroke-width="5" stroke-dasharray="12 8"/>{/if}
        <path d={row.path} stroke="var(--meter)" stroke-width="2.5" stroke-linecap="round" vector-effect="non-scaling-stroke"/>
        <circle cx="780" cy={320-290*level} r="11" fill="var(--meter)"/>
      </svg>
    {:else if style==="Switch"}
      <div class="signal" class:on={!!row.value}><span></span>{row.value?"ON":"OFF"}</div>
    {:else if style==="Deviation"}
      <div class="balance">
        <span>{delta>0?"+":""}{row.format(delta)} from {row.format(offset)}</span>
        <div><b style:width={100*deviation+"%"} style:left={100*(delta<0?.5-deviation:.5)+"%"}></b></div>
      </div>
    {:else if style==="Digital"}
      <div class="progress" style:--value={level*100+"%"}>
        {#if limit!==undefined}<div class="notch limit" style:--at={limit*100+"%"}></div>{/if}
        {#if peak!==undefined}<div class="notch" style:--at={peak*100+"%"}></div>{/if}
      </div>
    {/if}
    {#if row.quality}<strong class="status">{row.quality}</strong>
    {:else}<strong>{row.format(row.value)} <small>{row.units}</small></strong>{/if}
    {#if style==="Dual"}
      {#if second}
        <div class="paired"><span>{second.name}</span><b>{second.quality||second.format(second.value)} {second.units}</b></div>
      {:else}<span class="secondary">Choose a second channel</span>{/if}
    {/if}
  {/if}
</div>
<div class="foot">
  <small>{#if row.scaleKind==="Constant"}Constant · {row.format(row.min)}{:else}{row.scaleKind==="Observed"?"Observed · ":""}min {row.format(row.min)} · max {row.format(row.max)}{/if}</small>
  {#if warning}<small class="threshold" title={"Warning "+(warning.below?"below":"above")+" "+warning.value+" "+row.units}>{warning.below?"↓":"↑"} {row.format(warning.value,true)}</small>{/if}
</div>

<style>
  .instrument,.quality{display:flex;align-items:center;justify-content:center;flex-direction:column;gap:var(--space-2);min-width:0}
  .instrument{position:relative;overflow:hidden;container-type:size;flex:1;width:100%;min-height:5em;font:1em var(--mono);color:var(--text)}
  .instrument,.paired b{font-variant-numeric:tabular-nums}
  .instrument strong,.foot,.paired b,.balance span,.bars span{user-select:text}
  .quality,.status,.secondary{font-family:var(--ui)}
  .quality,.secondary,.balance,.foot{color:var(--dim)}
  .quality strong{font-size:1.2em;font-weight:500}
  strong{font-size:clamp(1em,min(13cqw,32cqh),3.25em);line-height:1.1;letter-spacing:-.045em}
  strong small{font-size:.4em;font-weight:400;letter-spacing:0;color:var(--dim)}
  svg{fill:none;overflow:visible;pointer-events:none}
  svg text{text-anchor:middle;dominant-baseline:middle;font:600 12px var(--mono);font-variant-numeric:tabular-nums;fill:var(--text)}
  svg .units{font-size:11px;fill:var(--dim)}
  .gauge{gap:0}
  .dial{height:min(74cqh,76cqw);width:100%;flex:none}
  .gauge strong{white-space:nowrap}
  .gauge .status{color:var(--dim);font-size:clamp(.9em,min(11cqw,18cqh),1.3em);font-weight:500;letter-spacing:0}
  .dial text{paint-order:stroke;stroke:var(--panel);stroke-width:4px;stroke-linejoin:round}
  .gauge strong{font-size:min(11cqw,18cqh);text-align:center}
  @container (height < 11em){
    .dial text{font-size:14px}
    .dial .units{font-size:13px}
  }
  .spark{height:51%;width:94%}
  .foot{font:.86em var(--mono);font-variant-numeric:tabular-nums;display:flex;justify-content:center;gap:var(--space-2);max-width:100%;flex-wrap:wrap}
  .foot small{font-size:inherit}
  .threshold{color:var(--focus)}
  .instrument.vertical{flex-direction:row;gap:8%}
  .bars,.balance{width:92%;display:flex;flex-wrap:wrap;justify-content:space-between;gap:var(--space-2);color:var(--dim);font-size:.86em}
  .track{order:-1;width:100%;position:relative;height:2em}
  .track::before{content:"";position:absolute;inset:0;background:linear-gradient(to right,var(--meter) var(--value),var(--track) 0);mask:repeating-linear-gradient(90deg,#000 0 2.6%,transparent 2.6% 3.333%)}
  .notch{position:absolute;left:var(--at);width:2px;top:-3px;bottom:-3px;background:var(--text)}
  .notch.limit{background:var(--focus);width:3px;top:-6px;bottom:-6px}
  .vertical .bars{height:95%;width:4em;flex-flow:column-reverse;align-items:center}
  .vertical .track{order:0;flex:1;width:2em}
  .vertical .track::before{background:linear-gradient(to top,var(--meter) var(--value),var(--track) 0);mask:repeating-linear-gradient(0deg,#000 0 4%,transparent 4% 5%)}
  .vertical .notch{top:auto;bottom:var(--at);width:auto;height:2px;left:-.35em;right:-.35em}
  .vertical strong{font-size:clamp(1em,11cqw,2.4em)}
  .progress{position:relative;width:85%;height:4px;background:linear-gradient(to right,var(--meter) var(--value),var(--track) 0);order:1;margin:var(--space-2) auto}
  .signal {font-weight:bold;display:flex;gap:var(--space-2);align-items:center;border:1px solid var(--line);padding:var(--space-1) var(--space-3);border-radius:2em;font-size:min(14cqw,24cqh);color:var(--dim)}
  .signal+strong{font-size:clamp(1em,min(16cqw,30cqh),3em)}
  .signal span{height:.65em;width:.65em;border-radius:50%;border:2px solid}
  .signal.on{color:var(--meter);background:color-mix(in srgb,var(--meter) 9%,transparent);border-color:currentColor}
  .on span{background:currentColor}
  .paired{display:flex;align-items:center;justify-content:space-between;width:95%;gap:var(--space-4);padding-top:var(--space-2)}
  .paired span{color:var(--dim);font:1em var(--ui)}
  .paired b{white-space:nowrap;color:var(--meter);font-size:1.2em}
  .balance{justify-content:center}
  .balance div{width:100%;position:relative;height:1.25em;background:var(--track)}
  .balance div::after{content:"";position:absolute;inset:-.24em auto -.24em 50%;width:2px;background:var(--text)}
  .balance b{position:absolute;inset-block:0;background:var(--meter)}
  @container (height < 6em){
    .vertical .bars{height:100%;gap:var(--space-1)}
    .vertical .track{width:1.25em}
    .dial{width:48%;position:absolute;left:0;height:100%}
    .dial text{display:none}
    .gauge strong{margin-left:48%;font-size:min(9cqw,26cqh)}
    .gauge strong small{font-size:.56em}
    .spark{height:38%}
  }
</style>
