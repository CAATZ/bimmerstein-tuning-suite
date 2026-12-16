import assert from "node:assert/strict";

// Tile and Cascade must operate directly on the two live table windows.
export async function checkWindows(page) {
  const button = name => page.getByRole("button", { name, exact: true });
  const first = page.getByTestId("window-0-0");
  const second = page.getByTestId("window-1-0");
  await page.getByTestId("table-1-0").click();
  await second.getByTestId("cell-0-1").filter({hasText:"50.25"}).waitFor();
  const arrange = async name => {
    await button("Window menu").click();
    await button(name).click();
  };
  await arrange("Tile");
  const a=await first.boundingBox(), b=await second.boundingBox();
  assert.ok(a.x+a.width<=b.x+1 || a.y+a.height<=b.y+1);
  const firstCell=first.getByRole("gridcell").first();
  await firstCell.dblclick();
  await firstCell.locator("input").fill("6.00");
  await page.keyboard.press("Enter");
  await firstCell.filter({hasText:"6.00"}).waitFor();
  await second.getByRole("gridcell").first().filter({hasText:"-16.50"}).waitFor();
  await page.keyboard.press("Control+z");
  await firstCell.filter({hasText:"-16.50"}).waitFor();
  assert.deepEqual(await first.boundingBox(),a);
  await arrange("Cascade");
  const front=await first.boundingBox(),back=await second.boundingBox();
  assert.ok(front.y>back.y && front.y<back.y+back.height);
  await button("Restore").click();
  await first.getByTestId("cell-0-0").waitFor();
  await second.getByRole("gridcell").first().waitFor();
}
