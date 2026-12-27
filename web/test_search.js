// Run against a local build with the Playwright CLI. This file stays outside the site.
async page => {
  const base = new URL(page.url());
  if (base.hostname !== "127.0.0.1") throw Error("Open the local library first");
  await page.setViewportSize({width: 360, height: 740});
  const prefix = base.pathname.match(/^\/versions\/[^/]+\//)?.[0] ?? "/";
  const index = await page.evaluate(async path => (await fetch(path)).json(), prefix + "search.json");
  if (!index.every(row => row.url.startsWith(prefix))) throw Error("Search leaves this edition");
  const queries = index.map(row => [row.url.startsWith(prefix + "commands/") ? row.title : row.code, row.url]);
  if (queries.length !== 209 || new Set(queries.map(([key]) => key)).size !== queries.length) {
    throw Error("Unexpected command or publication keys");
  }
  for (const [key, expected] of queries) {
    // WL-1000 and WL-10000 must each lead to their own manual.
    const url = new URL(prefix + "search/", base);
    url.searchParams.set("q", key.toLowerCase());
    await page.goto(url.href);
    const first = page.locator("#results li a").first();
    const link = await first.getAttribute("href", {timeout: 5000});
    if (link !== expected) throw Error(key + " returned " + link + " before " + expected);
    if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth)) {
      throw Error("Results exceed the mobile viewport for " + key);
    }
  }
  await page.goto(new URL(prefix + "search/?q=ZZZNONEXISTENT", base).href);
  await page.locator("#status").filter({hasText: "No matches"}).waitFor({timeout: 5000});
  if (await page.locator("#results li").count()) throw Error("Stale search results");
  return {exact: queries.length, empty: true};
}
