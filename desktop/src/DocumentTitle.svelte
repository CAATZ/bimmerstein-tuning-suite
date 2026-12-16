<script lang="ts">
  import { elideMiddle } from "./workspace";
  let { text, scale }: { text: string; scale: number } = $props();
  let width = $state(0);
</script>

<span class="doc-title" data-full={text} title={text} bind:clientWidth={width}>{elideMiddle(text,width,scale)}</span>

<style>
  .doc-title {min-width:0;overflow:hidden;white-space:nowrap;text-overflow:clip}
  /* Keep the natural tab width independent of its shortened label. */
  .doc-title::before {content:attr(data-full);display:block;visibility:hidden;height:0}
</style>
