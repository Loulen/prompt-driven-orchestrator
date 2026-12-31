import { chromium } from "@playwright/test";
import http from "node:http"; import fs from "node:fs"; import path from "node:path";
const root = process.env.OUT, S = "/tmp/shots771/";
const T = { ".js": "text/javascript", ".css": "text/css", ".html": "text/html", ".svg": "image/svg+xml", ".woff2": "font/woff2" };
const srv = http.createServer((q, r) => { const p = path.join(root, q.url.split("?")[0] === "/" ? "index.html" : q.url.split("?")[0]); fs.readFile(p, (e, b) => { r.writeHead(e ? 404 : 200, { "content-type": T[path.extname(p)] ?? "text/plain" }); r.end(e ? "" : b); }); }).listen(0);
const url = `http://127.0.0.1:${srv.address().port}/`;
const b = await chromium.launch();
const out = [];
const only = process.argv[2];
async function scene(name, n, fn) {
  if (only && !name.match(only)) return;
  const p = await b.newPage({ viewport: { width: 1280, height: 860 } });
  p.setDefaultTimeout(5000); const errs = []; p.on("pageerror", (e) => errs.push(String(e))); p.on("console", (m) => m.type() === "error" && errs.push(m.text().slice(0, 200)));
  await p.goto(url + `#ecran-${n}`); await p.waitForSelector("[data-run-row]"); await p.waitForTimeout(400);
  const log = (...a) => out.push(`${name}: ${a.join(" ")}`);
  const shot = (s) => p.screenshot({ path: `${S}${name}-${s}.png` });
  try { await fn(p, log, shot); } catch (e) { log("ERR", String(e).slice(0, 400)); await shot("err"); }
  if (errs.length) log("console:", [...new Set(errs)].slice(0, 4).join(" | "));
  await p.close();
}
const row = (p, name) => p.locator("[data-run-row]", { hasText: name }).first();
const toasts = (p) => p.locator(".d-toast__text").allInnerTexts();
const slow = (p) => p.getByRole("radio", { name: "lent (10 s)" }).click();
const active = (p) => p.evaluate(() => { const a = document.activeElement; return `${a.tagName}.${a.className} «${(a.getAttribute("aria-label") ?? a.textContent).slice(0, 40)}»`; });
await Promise.all([
  scene("s1", 1, async (p, log, shot) => {
    await row(p, "Add guest").hover(); await p.waitForTimeout(300); await shot("hover");
    await row(p, "Migrate payments").hover(); await row(p, "Migrate payments").getByTestId("archive-run-button").hover(); await p.waitForTimeout(700); await shot("grey");
    await slow(p); await row(p, "Add guest").hover(); await row(p, "Add guest").getByTestId("archive-run-button").click(); await p.waitForTimeout(900); await shot("wait");
    await p.getByRole("radio", { name: "rapide" }).click();
    await row(p, "Empty cart").hover(); await row(p, "Empty cart").getByTestId("archive-run-button").click(); await p.waitForTimeout(800); log("1st", await toasts(p));
    await p.waitForTimeout(9200); log("both", await toasts(p)); await shot("end");
    await p.getByTestId("toast-action").click(); await p.waitForTimeout(900); await shot("show");
  }),
  scene("s2", 2, async (p, log, shot) => {
    const g = p.getByTestId("run-group-chevron").filter({ hasText: "Storefront" });
    await g.hover(); await g.getByTestId("run-group-archive").hover(); await p.waitForTimeout(700); await shot("hover");
    await slow(p); await g.hover(); await g.getByTestId("run-group-archive").click(); await p.mouse.move(900, 500); await p.waitForTimeout(6500); await shot("wait");
    await p.waitForTimeout(5500); log(await toasts(p)); await shot("end");
    log("rows", (await p.locator("[data-run-row] .lp-name").allInnerTexts()).join(" / "));
  }),
  scene("s3", 3, async (p, log, shot) => {
    await p.getByTestId("bulk-action-archive").hover(); await p.waitForTimeout(700); await shot("hover");
    await slow(p); await p.getByTestId("bulk-action-archive").click(); await p.waitForTimeout(3600); await shot("wait");
    await p.waitForTimeout(7500); log(await toasts(p)); await shot("end");
  }),
  scene("s3b", 3, async (p, log) => {
    await row(p, "Documentation").count(); await p.locator(".lp-scroll").focus(); await p.keyboard.press("Delete"); await p.waitForTimeout(1900); log("Delete:", await toasts(p), "ticked", await p.locator(".lp-row[data-checked]").count(), await active(p));
  }),
  scene("s4", 4, async (p, log, shot) => {
    await p.getByTestId("bulk-action-archive").click(); await p.waitForTimeout(2200); await shot("dialog"); log(await active(p), "|", await toasts(p));
    for (let i = 0; i < 5; i++) { await p.keyboard.press("Tab"); log("tab", await active(p)); }
    await p.keyboard.press("Escape"); await p.keyboard.press("Escape"); await p.waitForTimeout(200); log("closed", await active(p), "ticked", await p.locator(".lp-row[data-checked]").count());
    await p.getByTestId("bulk-action-archive").click(); await p.waitForTimeout(900); await p.getByTestId("bulk-override").click(); await p.waitForTimeout(900); log("forced", await toasts(p));
  }),
  scene("s4b", 4, async (p, log, shot) => {
    await slow(p); await p.getByTestId("bulk-action-archive").click(); await p.getByLabel("Reply").click(); await p.keyboard.type("Please also check the coupon codes, ", { delay: 60 }); await p.waitForTimeout(9000);
    await p.keyboard.type("thanks."); log(await toasts(p), await p.getByLabel("Reply").inputValue()); await shot("review");
    await p.waitForTimeout(7000); log("sticky", await toasts(p)); await p.getByTestId("toast-action").click(); await p.waitForTimeout(300); log("dialog", await active(p)); 
  }),
  scene("s5", 5, async (p, log, shot) => {
    const y = await row(p, "Empty cart").boundingBox(); await row(p, "Empty cart").hover(); const st = () => p.evaluate(() => document.querySelector(".lp-scroll").scrollTop); const a = await st();
    await shot("before"); await row(p, "Empty cart").getByTestId("archive-run-button").click(); await p.waitForTimeout(900); await shot("end"); log("scroll", a, await st(), "archived open", await p.getByTestId("run-archived-chevron").getAttribute("aria-expanded"), await toasts(p));
  }),
  scene("t5", 5, async (p, log, shot) => {
    await p.getByRole("radio", { name: "Aujourd'hui" }).click(); await p.waitForTimeout(400); await row(p, "Empty cart").hover(); await shot("hover"); await row(p, "Empty cart").getByTestId("run-row-menu").click(); await p.getByTestId("run-menu-cleanup").click(); await p.waitForTimeout(700); await shot("confirm"); await p.getByTestId("cleanup-confirm-button").click(); await p.waitForTimeout(1000); await shot("end"); log("archived open", await p.getByTestId("run-archived-chevron").getAttribute("aria-expanded"), "toasts", await toasts(p));
  }),
  scene("x1", 1, async (p, log) => {
    for (const n of ["Add guest", "Compress the images", "Fix the flaky"]) { await row(p, n).hover(); await row(p, n).getByTestId("archive-run-button").click(); await p.waitForTimeout(150); }
    await p.waitForTimeout(900); log("three rows in a row:", await toasts(p));
    await row(p, "Redesign").focus(); await p.keyboard.press("Tab"); for (let i = 0; i < 4 && !(await active(p)).includes("«Archive»"); i++) await p.keyboard.press("Tab"); log("kbd on", await active(p)); await p.keyboard.press("Enter"); await p.waitForTimeout(900); log("kbd after", await active(p), await toasts(p));
    await row(p, "Packing").getByTestId("run-select-control").click(); await row(p, "Export the").getByTestId("run-select-control").click({ modifiers: ["Shift"] }); log("highlighted text:", JSON.stringify(await p.evaluate(() => getSelection().toString())), "ticked", await p.locator(".lp-row[data-checked]").count());
  }),
  scene("x4", 4, async (p, log, shot) => {
    await p.locator("input[type=checkbox]").check(); await p.waitForTimeout(300); await p.getByTestId("bulk-action-archive").click(); await p.waitForTimeout(2200); await shot("fail"); log(await toasts(p), "ticked", await p.locator(".lp-row[data-checked]").count());
  }),
]);
console.log(out.sort().join("\n")); await b.close(); srv.close();
