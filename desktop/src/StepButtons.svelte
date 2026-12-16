<script lang="ts">
  import type {View} from "./document";
  import {editSteps,stepHint} from "./edit-steps";
  let {view,raw=false,disabled,hint,onstep}:{
    view:View;raw?:boolean;disabled:boolean;hint?:string;onstep:(amount:number)=>void;
  }=$props();
  const names=["Fine","Coarse"] as const;
  const steps=$derived(editSteps(view,raw));
</script>

<div role="group" aria-label="Quick adjustments" class="steps">
  {#each names as name}
    {@const coarse=name==="Coarse"}
    {@const amount=coarse?steps.coarse:steps.fine}
    <div class="pair">
      <span>{name}</span>
      {#each [-1,1] as sign}
        {@const symbol=sign>0?"+":"−"}
        <button aria-label={name+" "+symbol} disabled={disabled || !amount}
          aria-keyshortcuts={(coarse?"Shift+":"")+(sign>0?"PageUp":"PageDown")}
          title={hint || stepHint(steps,name,sign)}
          onclick={()=>onstep(sign*amount)}><b aria-hidden="true">{symbol}</b></button>
      {/each}
    </div>
  {/each}
</div>

<style>
  .steps,.pair {display:flex;align-items:center;white-space:nowrap}
  .steps {gap:var(--space-3);flex:none}
  .pair span {font-weight:500;margin-right:var(--space-1)}
  .pair:has(button:disabled) span {color:var(--dim)}
  button {width:var(--size,var(--control-sm));height:var(--size,var(--control-sm));padding:0;border-radius:4px 0 0 4px}
  button+button {border-radius:0 4px 4px 0;margin-left:-1px}
  button:is(:enabled:hover,:focus-visible) {z-index:1}
  b {font-size:1.25em;line-height:1;font-weight:500}
  @container editor (width < 46em) {
    .steps {gap:var(--space-2)}
    button {width:var(--control-sm)}
  }
  @container review (width < 25em) {
    .steps {gap:var(--space-1)}
  }
</style>
