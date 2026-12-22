// Renders the app icons and the boot splash from icon.svg and the logo below.
// Needs Node with Playwright and its Chromium: `node tools/brand/render.cjs`
const fs = require("fs");
const path = require("path");
const { chromium } = require("playwright");

const root = path.resolve(__dirname, "../..");
const out = (p) => path.join(root, "godot", p);
const svg = fs.readFileSync(path.join(__dirname, "icon.svg"), "utf8");
const font = fs.readFileSync(out("assets/fonts/SairaStencilOne-Regular.ttf")).toString("base64");

const LETTERS = [
  ["T", "#ffd23f", -3], ["U", "#7be36b", 2], ["M", "#35c2ff", -5], ["B", "#c77dff", 3],
  ["L", "#ff7ac6", -3], ["E", "#2ee6c0", 5], ["F", "#ff8a3f", 0], ["I", "#ff6f3c", 0],
  ["R", "#ff5a38", 0], ["E", "#ff4438", 0],
];
const letters = LETTERS.map(([c, color, turn]) =>
  `<b style="color:${color};transform:rotate(${turn}deg)"><i>${c}</i>${c}</b>`).join("");
const mascot = svg.slice(svg.indexOf('<g id="mascot"'), svg.lastIndexOf("</svg>"));
const splash = `<style>
  @font-face { font-family: L; src: url(data:font/ttf;base64,${font}) }
  body { margin: 0; height: 100vh; display: flex; flex-direction: column; align-items: center;
         justify-content: center; font: 190px L; }
  b { display: inline-block; position: relative; font-weight: 400; margin: 0 3px;
      filter: drop-shadow(0 12px 0 #171226); }
  i { position: absolute; inset: 0; z-index: -1; font-style: normal; color: #171226;
      -webkit-text-stroke: 30px #171226; stroke-linejoin: round; paint-order: stroke; }
</style><svg width="400" height="400" viewBox="40 60 940 940">${mascot}</svg><div>${letters}</div>`;

/** ICO and ICNS are thin containers around PNGs. */
function ico(images) {
  const head = Buffer.alloc(6 + 16 * images.length);
  head.writeUInt16LE(1, 2);
  head.writeUInt16LE(images.length, 4);
  let at = head.length;
  images.forEach(([size, png], i) => {
    const e = 6 + 16 * i;
    head.writeUInt8(size % 256, e);
    head.writeUInt8(size % 256, e + 1);
    head.writeUInt16LE(1, e + 4);
    head.writeUInt16LE(32, e + 6);
    head.writeUInt32LE(png.length, e + 8);
    head.writeUInt32LE(at, e + 12);
    at += png.length;
  });
  return Buffer.concat([head, ...images.map(([, png]) => png)]);
}
function icns(entries) {
  const chunk = (type, data) => {
    const head = Buffer.alloc(8);
    head.write(type, "latin1");
    head.writeUInt32BE(data.length + 8, 4);
    return Buffer.concat([head, data]);
  };
  return chunk("icns", Buffer.concat(entries.map(([type, png]) => chunk(type, png))));
}

(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage();
  const shot = async (html, width, height) => {
    await page.setViewportSize({ width, height });
    await page.setContent(html);
    await page.evaluate(() => document.fonts.ready);
    return page.screenshot({ omitBackground: true });
  };
  const png = {};
  for (const size of [16, 24, 32, 48, 64, 128, 256, 512, 1024]) {
    // Small icons do without the margin.
    const view = size < 64 ? "48 48 928 928" : "0 0 1024 1024";
    const html = `<style>body{margin:0}svg{display:block;width:${size}px;height:${size}px}</style>`;
    png[size] = await shot(html + svg.replace("0 0 1024 1024", view), size, size);
  }
  fs.writeFileSync(out("assets/brand/icon.png"), png[256]);
  fs.writeFileSync(out("assets/brand/splash.png"), await shot(splash, 1280, 720));
  fs.writeFileSync(out("export/icon.ico"),
    ico([16, 24, 32, 48, 64, 128, 256].map((s) => [s, png[s]])));
  fs.writeFileSync(out("export/icon.icns"), icns([
    ["ic11", png[32]], ["ic12", png[64]], ["ic07", png[128]], ["ic13", png[256]],
    ["ic08", png[256]], ["ic14", png[512]], ["ic09", png[512]], ["ic10", png[1024]],
  ]));
  await browser.close();
})();
