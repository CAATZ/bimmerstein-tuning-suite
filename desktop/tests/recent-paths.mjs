import assert from "node:assert/strict";
import {mkdir,mkdtempDisposable,readFile,writeFile} from "node:fs/promises";
import {join} from "node:path";
import {runPilot,results} from "./pilot.mjs";

await mkdir(results,{recursive:true});
await using profile=await mkdtempDisposable(join(results,"Recent paths "));
const a=join(profile.path,"east"),b=join(profile.path,"west");
const settings=join(profile.path,"settings.json");
for(const [folder,name,value] of [[a,"East",16],[b,"West",42]]){
  await mkdir(folder);
  await writeFile(join(folder,"demo.bin"),Buffer.from([79,75,value,0]));
  await writeFile(join(folder,"demo.xml"),`<rom><romid><xmlid>${name}</xmlid>
    <internalidaddress>0</internalidaddress><internalidstring>OK</internalidstring><filesize>4</filesize></romid>
    <table type="1D" name="${name} gain" storageaddress="02"/></rom>`);
}
await runPilot(async page=>{
  await page.getByTestId("rom-0").waitFor();
  await page.getByRole("button",{name:"File menu"}).click();
  await page.locator(".menubar button:enabled").filter({hasText:"Recent files"}).waitFor();
},["--def","demo.xml","--open","demo.bin"],profile.path,a);
const prefs=JSON.parse(await readFile(settings,"utf8"));
assert.equal(prefs.recent[0].path,join(a,"demo.bin"));
assert.equal(prefs.recent[0].explicit[0],join(a,"demo.xml"));
prefs.recent.push({path:"demo.bin",explicit:["demo.xml",null,null]});
await writeFile(settings,JSON.stringify(prefs));
await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const welcome=page.getByRole("region",{name:"Welcome"});
  const files=welcome.getByRole("button",{name:/demo\.bin/});
  await files.nth(1).click();
  await page.getByRole("status").filter({hasText:"original folder"}).waitFor();
  assert.equal(await page.getByTestId("rom-0").count(),0);
  await files.first().click();
  await page.getByRole("searchbox",{name:"Filter tables"}).fill("East gain");
  await page.getByTestId("table-0-0").click();
  await page.getByTestId("cell-0-0").filter({hasText:"16"}).waitFor();
},[],profile.path,b);
console.log("Recent file and definition keep their launch directory after restart.");
