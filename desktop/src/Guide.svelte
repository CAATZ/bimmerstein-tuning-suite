<script lang="ts">
  import guide from "../../docs/USER_GUIDE.md?raw";
  let search=$state("");
  function plain(s:string){
    return s.replaceAll("**","").replaceAll(String.fromCharCode(96),"").replace(/\[([^\]]+)\]\([^)]+\)/g,"$1").trim();
  }
  const topics=guide.trim().split(/\r?\n(?=##+ )/).map(part=>{
    const [title,...lines]=part.split(/\r?\n/);
    const body=lines.filter(s=>s.trim()&&!s.startsWith("| ---")&&!s.startsWith("| Task ")&&!s.startsWith(String.fromCharCode(96).repeat(3)));
    return {title:title.replace(/^#+ /,""),body:body.map(plain)};
  });
  const visible=$derived.by(()=>{
    const terms=search.toLowerCase().trim().split(/\s+/);
    return topics.map(({title,body})=>({title,body:body.filter(line=>{
      const text=(title+" "+line).toLowerCase();
      return terms.every(t=>text.includes(t));
    })})).filter(topic=>topic.body.length);
  });
  let content:HTMLDivElement;
</script>

<div class="search">
  <input type="text" aria-label="Search manual" placeholder="Search manual…" bind:value={search} oninput={()=>content.scrollTop=0}/>
  <select aria-label="Go to topic" onchange={e=>{
    content.querySelectorAll("h3")[Number(e.currentTarget.value)]?.scrollIntoView({block:"start"});
    e.currentTarget.value="";
  }}>
    <option value="" disabled selected>Go to topic…</option>
    {#each visible as topic,i}<option value={i}>{topic.title}</option>{/each}
  </select>
</div>
<!-- svelte-ignore a11y_no_noninteractive_tabindex (The scrollable manual needs keyboard focus for Page Up and Page Down.) -->
<div class="topics" tabindex="0" role="region" aria-label="Manual topics" bind:this={content}>
  {#each visible as topic}
    <h3>{topic.title}</h3>
    {#each topic.body as line}
      {#if line.startsWith("| ")}
        <p><strong>{line.split("|")[1]}</strong><br/>{line.split("|")[2]}</p>
      {:else}
        <p>{line}</p>
      {/if}
    {/each}
  {:else}<p role="status">No matching topics</p>{/each}
</div>

<style>
  .search{display:flex;gap:var(--space-2);flex-wrap:wrap;padding:var(--space-2) var(--space-1)}
  input,select{flex:1 1 10em;min-width:0;min-height:var(--control-md);font:inherit;color:inherit;background:var(--control);border:1px solid var(--input-line);border-radius:var(--radius);padding:var(--space-1) var(--space-2)}
  .topics{min-height:0;overflow:auto;padding-inline:var(--space-1) var(--space-3);user-select:text}
  h3{color:var(--text);font-size:1.08em;margin:var(--space-4) 0 var(--space-2)}
  p{margin:var(--space-2) 0}
</style>
