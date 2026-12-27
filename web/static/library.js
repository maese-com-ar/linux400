"use strict";

const printButton = document.getElementById("print");
if (printButton) {
  printButton.hidden = false;
  printButton.addEventListener("click", () => window.print());
}

async function searchLibrary(status) {
  const query = (new URLSearchParams(location.search).get("q") || "").trim().slice(0, 100);
  document.getElementById("query").value = query;
  if (!query) return;
  const normalized = query.toLowerCase();
  const terms = [...new Set(normalized.split(/\s+/))];
  status.textContent = "Searching the library…";
  try {
    const response = await fetch("/search.json");
    if (!response.ok) throw new Error("Index unavailable");
    const rows = await response.json();
    const matches = [];
    for (const row of rows) {
      const label = (row.title + " " + row.code).toLowerCase();
      const text = row.text.toLowerCase();
      if (!terms.every(t => label.includes(t) || text.includes(t))) continue;
      // A complete publication number takes priority over a longer prefix match.
      const exact = row.title.toLowerCase() === normalized || row.code.toLowerCase() === normalized;
      const score = (text.includes(normalized) ? 3 : 0) + terms.filter(t => label.includes(t)).length * 10;
      const start = Math.max(0, text.indexOf(terms[0]) - 58);
      matches.push({row, exact, score, start});
    }
    matches.sort((a, b) => Number(b.exact) - Number(a.exact) || b.score - a.score
      || a.row.title.localeCompare(b.row.title, "en"));
    const results = document.getElementById("results");
    for (const {row, start} of matches) {
      const li = document.createElement("li");
      const link = document.createElement("a");
      link.href = row.url;
      link.textContent = row.title + " — " + row.code;
      const snippet = document.createElement("p");
      snippet.textContent = (start ? "…" : "") + row.text.slice(start, start + 185)
        + (row.text.length > start + 185 ? "…" : "");
      li.append(link, snippet);
      results.append(li);
    }
    status.textContent = matches.length
      ? matches.length + (matches.length === 1 ? " match" : " matches") + " for “" + query + "”"
      : "No matches. Check the spelling or use fewer words.";
  } catch {
    status.textContent = "The search index is unavailable. Browse the library or the command index.";
  }
}

const statusLine = document.getElementById("status");
if (statusLine) searchLibrary(statusLine);
