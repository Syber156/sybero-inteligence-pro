// Renderiza a logomarca SVG em PNGs (Chromium/Playwright) para ícones Windows/Android.
// Desenvolvido por Marcelo de Oliveira Lima
const { chromium } = require('playwright');
const fs = require('fs'); const path = require('path');
(async () => {
  const root = path.resolve(__dirname, '..');
  const svg = fs.readFileSync(path.join(root, 'shared/assets/brand/logo.svg'), 'utf8');
  const b = await chromium.launch(); const p = await b.newPage();
  for (const s of [16, 24, 32, 48, 64, 128, 256, 512, 1024]) {
    await p.setViewportSize({ width: s, height: s });
    await p.setContent(`<html><body style="margin:0;background:transparent">${svg.replace('width="256" height="256"', `width="${s}" height="${s}"`)}</body></html>`);
    await p.screenshot({ path: path.join(root, `shared/assets/brand/png/logo-${s}.png`), omitBackground: true });
  }
  await b.close();
})();
