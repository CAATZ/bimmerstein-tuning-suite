import assert from "node:assert/strict";
import {mkdtempDisposable,writeFile} from "node:fs/promises";
import {join} from "node:path";
import {results,runPilot,scale} from "./pilot.mjs";

await using dir=await mkdtempDisposable(join(results,"Folded coordinates "));
const bin=join(dir.path,"Airflow.bin"),def=join(dir.path,"Map.xml");
const image=Buffer.alloc(0x6000);
image.write("OK");
for(let i=0;i<256;i++)image.writeUInt16LE(i*i>>2,0x100+2*i);
await writeFile(bin,image);
const axis=(direction,name,data)=>`<table type="Static ${direction} Axis" name="${name}">${data.map(n=>"<data>"+n+"</data>").join("")}</table>`;
const storage='storageaddress="100" storagetype="uint16" endian="little"';
const flow='<scaling units="kg/hr [Limit = 4096]" expression="x*0.0625" format="0.00"/>';
const voltages=Array.from({length:256},(_,i)=>Math.round(i*500/256)/100);
await writeFile(def,`<rom><romid><xmlid>MAP</xmlid><internalidaddress>0</internalidaddress><internalidstring>OK</internalidstring><filesize>24kb</filesize></romid>
<table name="MAF" category="Sensors" type="3D" ${storage} sizex="16" sizey="16">${flow}
${axis("X","0 to 5 Volts - Each row is approximately 0.3 Volts wide",Array.from({length:16},(_,i)=>i*2/100))}
${axis("Y","0 to 5 Volts",[0,.32,.64,.96,1.26,1.58,1.9,2.2,2.52,2.82,3.14,3.46,3.78,4.08,4.4,4.7])}</table>
<table name="Transfer" category="Sensors" type="2D" ${storage} sizey="256">${flow}
${axis("Y","Volts",voltages)}</table></rom>`);

await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const cdp=await page.context().newCDPSession(page);
  const resize=(width,height)=>cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
  await resize(1540,900);
  const id=n=>page.getByTestId(n);
  await page.getByRole("searchbox",{name:"Filter tables"}).fill("MAF");
  await id("table-0-0").click();
  await id("cell-0-15").click();
  await id("surface-toggle").click();
  const surface=id("surface"),readout=id("surface-selection");
  await id("plot").and(page.locator('[data-rendered="true"]')).waitFor();
  await readout.getByText("0.29 V",{exact:true}).waitFor();
  await surface.getByLabel("Slice",{exact:true}).selectOption("Row");
  assert.deepEqual(await surface.locator(".axis span").allTextContents(),["0","Voltage (V)","0.29"]);
  await surface.getByLabel("Slice",{exact:true}).selectOption("Surface");
  await id("cell-1-0").click();
  await readout.getByText("0.31 V",{exact:true}).waitFor();
  const ticks=await id("plot").locator("canvas").first().evaluateHandle(canvas=>{
    const ctx=canvas.getContext("2d"),paint=ctx.fillText.bind(ctx),labels=[];
    ctx.fillText=(s,...args)=>{labels.push(s);paint(s,...args);};
    return labels;
  });
  await surface.getByLabel("Camera view").selectOption("Top");
  const ends=labels=>labels.includes("0.30")&&labels.includes("4.70");
  await page.waitForFunction(ends,ticks);
  await ticks.evaluate(labels=>labels.length=0);
  await surface.getByLabel("Camera view").selectOption("Isometric");
  for(const [w,h] of [[1540,900],[1000,700]]){
    await resize(w,h);
    await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))));
    await page.waitForFunction(ends,ticks);
    await ticks.evaluate(labels=>labels.length=0);
    await readout.getByText("0.31 V",{exact:true}).waitFor();
    assert.ok(await id("plot").evaluate(el=>el.clientHeight>60));
    await surface.screenshot({path:join(results,"folded-"+w+"-"+scale+".png")});
  }
  await ticks.dispose();
},["--def",def,"--open",bin]);
