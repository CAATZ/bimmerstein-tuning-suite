<script lang="ts">
  import type {View} from "./document";
  let {doc,busy,choose,focus=$bindable(),contentHeight=$bindable(0)}:{doc:View;busy:boolean;focus?:number;contentHeight?:number;choose:(name:string,offset?:number)=>void}=$props();
  let current=$derived(doc.cells[0][0]);
  let expanded=$state(false);
  const binary=(s:string)=>Array.from(s,d=>parseInt(d,16).toString(2).padStart(4,"0")).join("");
  const bits=$derived.by(()=>{
    if(!doc.word)return [];
    const saved=binary(doc.word.saved);
    return Array.from(binary(doc.word.current),(bit,i)=>{
      const pos=saved.length-1-i;
      const label=doc.flags?.find(f=>f.position===pos)?.name;
      return {pos,bit,label,changed:bit!==saved[i],detail:(label??"Bit "+pos)+(label?" · bit "+pos:"")+"  ·  "+saved[i]+" on disk  →  "+bit};
    });
  });
</script>

<div class="choices" bind:clientHeight={contentHeight}>
  {#if doc.flags?.length}
    <div class="flags">
      {#each doc.flags as flag,n}
        <label><input type="checkbox" checked={flag.on} disabled={!flag.editable || busy}
          onfocus={()=>focus=flag.position}
          onchange={e=>{e.currentTarget.checked=flag.on;choose(flag.name,n);}}/>
          {flag.name} <small>(bit {flag.position})</small></label>
      {/each}
    </div>
  {:else}
    {#if !doc.choices.includes(current.text)}
      <strong>Unrecognized value · {current.text}</strong>
    {/if}
    <div class:binary={doc.choices.length===2} class="options">
      {#each doc.choices as name}
        <button aria-label={name} aria-pressed={name===current.text} disabled={!current.editable || busy}
          onclick={()=>choose(name)}>{name}</button>
      {/each}
    </div>
  {/if}
  {#if doc.word}
    <details bind:open={expanded}>
      <summary>Raw bytes and bits</summary>
      {#if expanded}
        <div data-testid="flag-word" class="word">
          <div><b>0x{doc.word.current}</b> <small>{bits.length} bits{doc.word.endian?" · "+doc.word.endian+" endian":""} · {doc.word.current===doc.word.saved?"Matches disk":"Disk 0x"+doc.word.saved}</small></div>
          {#each doc.choice_bytes as bytes,n}
            <small>{doc.choices[n]} <code>{bytes}</code></small>
          {/each}
          <small>{focus===undefined?"Select a bit to inspect it":bits.find(item=>item.pos===focus)?.detail}</small>
          <div class="bits">
            {#each Array(bits.length/8) as _,i}
              <div class="byte">
                {#each bits.slice(i*8,i*8+8) as item}
                  <button class:changed={item.changed} class:named={!!item.label}
                    title={item.detail} aria-label={item.detail} aria-pressed={focus===item.pos}
                    onfocus={()=>focus=item.pos} onclick={()=>focus=item.pos}><span class:changed={item.changed} data-bit={item.pos}>{item.bit}</span></button>
                  {/each}
              </div>
            {/each}
          </div>
        </div>
      {/if}
    </details>
  {/if}
  {#if !current.editable&&!doc.flags?.some(f=>f.editable)}<strong>Read only</strong>{/if}
</div>

<style>
  .choices{display:grid;gap:var(--space-2);justify-items:start;align-content:start;max-width:100%;min-width:0}
  .flags,.options,.bits{display:flex;flex-wrap:wrap;gap:var(--space-1)}
  .flags{gap:var(--space-1) var(--space-6)}
  label{display:flex;gap:var(--space-2);align-items:center;min-height:var(--control-sm)}
  label:has(input:enabled){cursor:pointer}
  input{accent-color:var(--accent);margin:0;width:var(--icon-md);height:var(--icon-md)}
  small{color:var(--dim);font-size:.94em}
  .options button{min-width:min(7em,100%);min-height:var(--control-sm);overflow-wrap:anywhere}
  .binary{display:grid;width:min(100%,24em);grid-template-columns:repeat(auto-fit,minmax(min(100%,11em),1fr));grid-auto-rows:1fr}
  .options button[aria-pressed=true]{background:color-mix(in srgb,var(--accent) 20%,var(--panel));border-color:var(--focus);box-shadow:inset 0 -2px var(--focus)}
  details{min-width:0;max-width:100%}
  summary{cursor:pointer;color:var(--dim);line-height:1.8;min-height:var(--control-sm)}
  summary:hover{color:var(--text)}
  .word{display:grid;grid-template-columns:minmax(0,1fr);gap:var(--space-1);margin-top:var(--space-1);overflow-wrap:anywhere}
  code{color:var(--text);font:1em var(--mono);margin-left:var(--space-2)}
  .word b{font:700 1.05em var(--mono);margin-right:var(--space-2);user-select:text}
  .bits{gap:var(--space-1) var(--space-2);overflow:auto;max-width:100%}
  .byte{display:flex;gap:var(--space-1)}
  .bits button{min-width:var(--control-sm);min-height:var(--control-sm);font:1em var(--mono);padding:0;border-radius:var(--radius);color:var(--dim);background:var(--bar);border-color:transparent}
  .bits button:nth-child(4){margin-right:var(--space-1)}
  .bits .named{background:var(--control);color:var(--text)}
  .bits button.changed{box-shadow:inset 0 -2px var(--warn);color:var(--warn)}
  .bits button[aria-pressed=true]{border-color:var(--focus)}
  strong{color:var(--warn)}
</style>
