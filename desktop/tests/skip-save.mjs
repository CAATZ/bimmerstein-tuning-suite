import {mkdir,mkdtempDisposable,readFile,writeFile} from "node:fs/promises";
import {join} from "node:path";
import assert from "node:assert/strict";
import {runPilot,results} from "./pilot.mjs";

await using dir=await mkdtempDisposable(join(results,"Skip save "));
const paths=["east","west"].map(p=>join(dir.path,p,"tune.bin"));
const def=join(dir.path,"index.xml");
await writeFile(def,'<rom><romid><xmlid>DEMO</xmlid><internalidaddress>0</internalidaddress><internalidstring>OK</internalidstring><filesize>8</filesize></romid><table type="1D" name="Gain" description="Mixture adjust" category="Trims" storageaddress="02"/></rom>');
for(const [i,p] of paths.entries()){
  await mkdir(join(p,".."));
  await writeFile(p,"OK"+i+"12345");
}
await writeFile(join(dir.path,"settings.json"),JSON.stringify({definitions:[def]}));
await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const button=name=>page.getByRole("button",{name,exact:true});
  const id=n=>page.getByTestId(n);
  const menu=async n=>{await button("File menu").click();await page.locator(".menubar .panel").getByRole("button",{name:n,exact:true}).click();};
  await id("rom-1").filter({hasText:"R2"}).waitFor();
  const tree=page.getByRole("navigation",{name:"Open ROMs"});
  await tree.getByRole("searchbox").fill("Mixture adjust");
  await id("table-0-0").click();
  await id("cell-0-0").press("PageUp");
  await id("cell-0-0").filter({hasText:"49"}).waitFor();
  await id("table-1-0").click();
  await id("cell-0-0").press("PageUp");
  await id("cell-0-0").filter({hasText:"50"}).waitFor();
  await writeFile(paths[0],"OK912345");
  await menu("Save All");
  await button("Skip and continue").click();
  await page.getByRole("status").filter({hasText:/Saved 1 ROM.*1 skipped/}).waitFor();
  assert.equal(await readFile(paths[0],"utf8"),"OK912345");
  assert.equal(await readFile(paths[1],"utf8"),"OK212345");
  // A description-only XML change keeps the same path, table count and definition ID.
  await writeFile(def,(await readFile(def,"utf8")).replace("Mixture adjust","Engine trim"));
  await id("table-1-0").click();
  await page.keyboard.press("F5");
  await page.getByRole("status").filter({hasText:/Reopened/}).waitFor();
  await id("table-1-0").waitFor({state:"detached"});
  await id("table-0-0").waitFor();
  await tree.getByRole("searchbox").fill("Engine trim");
  await id("table-1-0").waitFor();
  assert.equal(await id("table-0-0").count(),0);
  await page.keyboard.press("Control+q");
  const prompt=page.getByRole("dialog",{name:"Unsaved changes"});
  await prompt.waitFor();
  assert.equal(await prompt.getByRole("checkbox").count(),1);
  await prompt.getByRole("button",{name:"Discard and close",exact:true}).click();
  console.log("Skipped ROM remains dirty and the next ROM was saved.");
},paths.flatMap(file=>["--open",file]),dir.path);
