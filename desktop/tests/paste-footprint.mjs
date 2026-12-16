import assert from "node:assert/strict";
import {runPilot} from "./pilot.mjs";

await runPilot(async page=>{
  page.setDefaultTimeout(3500);
  const first=page.getByTestId("cell-0-0");
  const key=k=>page.keyboard.press(k);
  await first.click();
  const paste=text=>first.evaluate((el,value)=>{
    const data=new DataTransfer();
    data.setData("text/plain",value);
    el.dispatchEvent(new ClipboardEvent("paste",{clipboardData:data,bubbles:true,cancelable:true}));
  },text);
  // Excel pads the header to the width of the copied rectangle.
  await key("Control+a");
  await key("PageUp");
  const values=()=>page.locator("td[role=gridcell]").allInnerTexts();
  await first.filter({hasText:"-15.75"}).waitFor();
  await first.click();
  await paste("[Selection3D]\t\r\n-16.5\t-9\r\n-1.5\t6\r\n");
  await page.getByRole("status").filter({hasText:"Pasted · 4 changed"}).waitFor();
  assert.deepEqual(await values(),["-16.50","-9.00","-1.50","6.00"]);
  await key("Control+z");
  await first.filter({hasText:"-15.75"}).waitFor();
  assert.deepEqual(await values(),["-15.75","-8.25","-0.75","6.75"]);
  await key("Control+z");
  await first.filter({hasText:"-16.50"}).waitFor();
  await first.click();
  await page.evaluate(()=>{
    let text="";
    Object.defineProperty(navigator,"clipboard",{value:{
      readText:async()=>text,writeText:async value=>{text=value;}
    }});
  });
  const copied=()=>page.evaluate(()=>navigator.clipboard.readText());
  const copyAs=async name=>{
    const button=name=>page.getByRole("button",{name,exact:true});
    await button("Edit menu").click();
    await button("Copy as").click();
    await button(name).click();
    await page.getByRole("status").filter({hasText:"Copied selection"}).waitFor();
    return copied();
  };
  await key("Control+a");
  assert.equal(await copyAs("Copy transposed"),"-16.50\t-1.50\n-9.00\t6.00");
  const axes=await copyAs("Copy with axes (scaled)");
  assert.equal(axes,"[SelectionAxes]\t1600\t1920\n1\t-16.50\t-9.00\n2\t-1.50\t6.00");
  await first.click();
  await paste(axes);
  await page.getByRole("status").filter({hasText:"0 changed · 4 unchanged"}).waitFor();
  await first.click();
  await key("Shift+ArrowRight");
  const row=await copyAs("Copy with axes (scaled)");
  assert.equal(row,axes.split("\n").slice(0,2).join("\n"));
  await first.click();
  await paste(row);
  await page.getByRole("status").filter({hasText:"0 changed · 2 unchanged"}).waitFor();
  await key("Control+Shift+c");
  await page.getByRole("status").filter({hasText:"Copied table"}).waitFor();
  assert.equal(await copied(),"[Table3D]\n\t1600\t1920\n1\t-16.50\t-9.00\n2\t-1.50\t6.00");
  await first.click();
  await paste("[Selection3D]\n-16.50\tx\n3.00\t3.00");
  await page.getByTestId("cell-1-1").filter({hasText:"3.00"}).waitFor();
  const outline=page.locator("td .paste-outline");
  assert.equal(await outline.count(),3);
  assert.equal(await page.locator("td[aria-selected=true]").count(),3);
  assert.equal(await page.getByTestId("cell-0-1").locator(".paste-outline").count(),0);
  await first.click();
  await key("PageUp");
  await first.filter({hasText:"-15.75"}).waitFor();
  await key("Control+z");
  await first.filter({hasText:"-16.50"}).waitFor();
  assert.equal(await outline.count(),3);
  await key("Control+z");
  await page.getByTestId("cell-1-1").filter({hasText:"6.00"}).waitFor();
  assert.equal(await outline.count(),0);
  const set=page.getByLabel("Set value",{exact:true});
  await page.getByRole("combobox",{name:"Scale",exact:true}).selectOption({label:"Raw value"});
  if(!await set.isVisible())await page.getByRole("button",{name:"Set / Math…"}).click();
  await set.fill("0x2A");
  await set.press("Enter");
  await first.filter({hasText:"42"}).waitFor();
  await first.click();
  await key("Control+z");
  await first.filter({hasText:"10"}).waitFor();
  console.log("Labelled copy and paste, sparse paste footprint, undo boundaries and hexadecimal Set passed.");
});
