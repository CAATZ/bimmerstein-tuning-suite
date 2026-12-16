import assert from "node:assert/strict";
import { mkdir, mkdtempDisposable, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { results, runPilot, scale } from "./pilot.mjs";

await mkdir(results,{recursive:true});
await using dir=await mkdtempDisposable(join(results,"Review states "));
const def=join(dir.path,"maps.xml");
const files=["source.bin","donor.bin"].map(name=>join(dir.path,name));
await writeFile(def,`<rom><romid><xmlid>TEST</xmlid><internalidaddress>0</internalidaddress>
  <internalidstring>OK</internalidstring></romid>
  <table name="Gain" type="1D" storageaddress="2"/>
  <table name="Curve" type="2D" sizex="2" storageaddress="3"/>
</rom>`);
for(const [i,text] of ["OKabc","OKxyz"].entries()){
  const bytes=Buffer.alloc(0x50);
  bytes.write(text);
  await writeFile(files[i],bytes);
}

await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const cdp=await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1000,height:700,deviceScaleFactor:scale,mobile:false});
  const button=(scope,name)=>scope.getByRole("button",{name,exact:true});
  await page.getByTestId("rom-1").waitFor();
  await page.getByRole("searchbox",{name:"Filter tables"}).fill("Gain");
  await page.getByTestId("table-0-0").click();
  await page.getByTestId("cell-0-0").filter({hasText:"97"}).waitFor();

  // Observe real IPC transitions without delaying the pilot or replacing the bridge.
  const states=await page.evaluateHandle(()=>{
    const messages=[];
    const observer=new MutationObserver(()=>{
      const status=document.querySelector('dialog[aria-label="Review import"] [role=status]');
      if(status)messages.push(status.textContent.trim());
    });
    observer.observe(document.body,{childList:true,subtree:true,characterData:true});
    return {messages,observer};
  });
  await button(page,"Edit menu").click();
  await button(page,"Import into active table…").click();
  const review=page.getByRole("dialog",{name:"Review import"});
  await button(review,"Import 1 change").waitFor();
  const messages=await states.evaluate(({messages,observer})=>{observer.disconnect();return messages;});
  await states.dispose();
  assert.ok(messages.includes("Loading donor calibrations…"),JSON.stringify(messages));
  assert.ok(!messages.some(text=>text.includes("No matching donor calibration")),JSON.stringify(messages));
  assert.ok(await button(review,"Import 1 change").evaluate(el=>el.classList.contains("primary")));
  const filter=review.getByRole("searchbox");
  await filter.fill("curve");
  await review.getByText(/matching numeric table/).waitFor();
  assert.ok(await button(review,"Apply import").isDisabled());
  await filter.fill("no candidate");
  await review.getByRole("status").filter({hasText:"No matching donor calibration."}).waitFor();
  await filter.fill("gain");
  await button(review,"Import 1 change").waitFor();
  await button(review,"Cancel").click();

  await button(page,"Compare menu").click();
  await button(page,"Compare BINs…").click();
  const compare=page.getByRole("dialog",{name:"Compare BINs"});
  const list=compare.getByRole("region",{name:"Table comparison"});
  await list.getByText("≠ Gain").waitFor();
  await compare.getByLabel("Left ROM").selectOption("1");
  await compare.getByRole("status").filter({hasText:"Choose Compare"}).waitFor();
  assert.equal(await list.innerText(),"");
  await button(compare,"Compare").click();
  await compare.getByLabel("Compare by").selectOption("Bytes");
  await list.getByText("Identical bytes").waitFor();
  assert.equal(await list.getAttribute("aria-busy"),"false");
  assert.equal(await compare.getByRole("alert").count(),0);
  await button(compare,"Close").click();
},["--def",def,"--open",files[0],"--open",files[1]]);
