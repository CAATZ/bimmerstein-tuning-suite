// Run against a bundled desktop. No system clipboard or browser profile is used.
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { glob, mkdir, readFile, stat } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { setTimeout as delay } from 'node:timers/promises';
import { chromium } from 'playwright-core';

const build = process.env.PILOT_BUILD === "release" ? "release" : "debug";
const desktop = resolve(import.meta.dirname, '..');
export const results = resolve(desktop, '../.local/results');
export const scale = Number(process.env.PILOT_SCALE || 1);

// Tree entries toggle. Use the tab when a workflow needs an existing table.
export async function showTable(page, rom, index) {
  const frame = page.getByTestId(`window-${rom}-${index}`);
  if (!await frame.count()) return page.getByTestId(`table-${rom}-${index}`).click();
  const name = await frame.getAttribute("aria-label");
  await page.locator(".tabs").getByRole("button", { name, exact: true }).click();
}

// The editor's --demo grid and the Logger's simulated data are independent.
export async function selectDemo(app) {
  const button=name=>app.getByRole("button",{name,exact:true});
  await button("More sources").click();
  await button("Demo data").click();
  await button("End demo").waitFor();
}

// Restrict memory measurements to this process and the WebView2 descendants it started.
export function workingSet(pid) {
  const script = `
    $ids = @(${pid})
    $edge = Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe'" -Property ProcessId,ParentProcessId
    do {
      $next = @($edge | Where-Object { $_.ParentProcessId -in $ids -and $_.ProcessId -notin $ids })
      foreach ($p in $next) { $ids += $p.ProcessId }
    } while ($next.Count)
    $items = Get-Process -Id $ids -ErrorAction SilentlyContinue
    $cpu = ($items | Measure-Object CPU -Sum).Sum
    Start-Sleep -Milliseconds 700
    $after = (Get-Process -Id $ids -ErrorAction SilentlyContinue | Measure-Object CPU -Sum).Sum
    [pscustomobject]@{idleCpuMsIn700ms=[Math]::Round(1000*($after-$cpu),1); processes=@($items).Count; sumWorkingSetMiB=[Math]::Round(($items | Measure-Object WorkingSet64 -Sum).Sum/1MB,1)} | ConvertTo-Json -Compress`;
  const stats=JSON.parse(execFileSync('powershell.exe', ['-NoProfile','-NonInteractive','-Command',script],
    {windowsHide:true, encoding:'utf8',timeout:10000}).trim());
  console.log('Host and WebView2',stats);
  return stats;
}

// Discover only this instance's ephemeral WebView2 endpoint.
async function connect(dir) {
  for (let attempt = 0; attempt < 150; attempt++) {
    for await (const file of glob('webview/**/DevToolsActivePort', { cwd: dir })) {
      const port = Number((await readFile(join(dir, file), 'utf8')).split('\n')[0]);
      if (port) return chromium.connectOverCDP(`http://127.0.0.1:${port}`, { timeout: 10000 });
    }
    await delay(100);
  }
  throw new Error('No WebView2 debugging endpoint in the pilot profile');
}

async function requestClose(page) {
  if (page.isClosed()) return;
  try {
    // A final keystroke (e.g. Undo) can return while Rust is still working.
    // The editor refuses close requests until that operation has settled.
    await page.locator('main[aria-busy="true"]').waitFor({state: 'detached', timeout: 10000});
    await page.evaluate(()=>window.dispatchEvent(new Event("requestclose")));
  } catch (e) {
    if (!page.isClosed() && !String(e).includes("closed")) throw e;
  }
}

export async function runPilot(exercise, args = ['--demo'], config = ':temporary:', cwd) {
  await mkdir(results, { recursive: true });
  const start = performance.now();
  const stage=process.env.PILOT_STAGE;
  if (stage && !/^private-pilot-[a-f0-9]{32}$/.test(stage)) throw new Error("Choose a private stage name.");
  const portable=process.env.PILOT_BUILD==="portable";
  const folder=portable?join(desktop,stage?"../.local/"+stage:"../release","portable"):
    stage?join(desktop, "../.local",stage):join(desktop, "src-tauri/target",build);
  const exe=portable?"BimmerStein-Tuning-Suite.exe":stage?"suite-pilot.exe":"suite-desktop.exe";
  const app = spawn(join(folder,exe), args, {
    cwd: cwd ?? folder,
    windowsHide: true,
    stdio: ['ignore', 'pipe', 'inherit'],
    env: {
      ...process.env,
      // The default selects the pilot's disposable session folder. Never touch the user's settings.
      BIMMERSTEIN_PILOT_CONFIG: config,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=0 --force-device-scale-factor=${scale}`,
    },
  });
  let browser, dir, ready = false;
  try {
    const lines = createInterface({ input: app.stdout });
    const [line] = await once(lines, 'line', { signal: AbortSignal.timeout(15000) });
    assert.match(line, /^PILOT_DIR=.+/);
    dir = line.slice('PILOT_DIR='.length);
    browser = await connect(dir);
    const context = browser.contexts()[0];
    const page = context.pages()[0] ?? await context.waitForEvent('page', { timeout: 10000 });
    const populated = ["--demo","--inspect"].includes(args[0]);
    await (populated ? page.getByTestId("cell-0-0") : page.locator("main[data-ready=true]")).waitFor({timeout:10000});
    ready = true;
    const elapsed = Math.round(performance.now()-start);
    console.log(portable?"Portable "+exe:stage?"Staged":build,populated?"to first populated grid including CDP, ms":"to workspace including CDP, ms",elapsed);
    try {
      await exercise(page, dir, app.pid,elapsed);
      await requestClose(page);
    } catch (e) {
      for(const [index,view] of context.pages().entries()){
        await view.screenshot({path:join(results,"failed-"+index+".png"),timeout:2500}).catch(()=>{});
        console.error(await view.locator('[role="status"]').allInnerTexts().catch(()=>[]));
      }
      if (!page.isClosed()) {
        await requestClose(page).catch(()=>{});
        await page.getByRole("button",{name:"Discard and close"}).click({timeout:800}).catch(()=>{});
      }
      throw e;
    }
  } finally {
    if (app.pid && app.exitCode === null && app.signalCode === null) {
      // dispatchEvent returns before the editor finishes its async close. Keep
      // WebView2 attached and avoid a second WM_CLOSE while Tauri shuts down.
      if (!ready) {
        // Startup failed before we could request a close through the editor.
        spawn('taskkill.exe', ['/pid', String(app.pid)], { windowsHide: true, stdio: 'ignore' });
      }
      const stop = setTimeout(() => {
        console.error(`Pilot ${app.pid} did not exit within 10 s. Forcing termination.`);
        app.kill();
      }, 10000);
      try {
        await once(app, 'exit');
      } finally {
        clearTimeout(stop);
      }
    }
    await browser?.close().catch(() => {});
  }
  assert.equal(app.signalCode, null, `Pilot terminated by ${app.signalCode}`);
  assert.equal(app.exitCode, 0);
  await assert.rejects(stat(dir), { code: 'ENOENT' });
  console.log('Temporary session removed.');
}
