"use strict";

const statusMessage = document.querySelector("#benchmark-status");
const figures = document.querySelector("#benchmark-figures");
const tableBody = document.querySelector("#benchmark-rows");
const fileNumber = new Intl.NumberFormat("en");
const milliseconds = new Intl.NumberFormat("en", { maximumFractionDigits: 6 });

function showNote(selector, note) {
  if (typeof note === "string" && note.trim()) {
    const element = document.querySelector(selector);
    element.textContent = note;
    element.hidden = false;
  }
}

function appendBenchmark(table, row, longestTime) {
  const tableRow = document.createElement("tr");
  const fixture = document.createElement("th");
  fixture.scope = "row";
  fixture.textContent = row.fixture;
  tableRow.append(fixture);

  const files = tableRow.insertCell();
  files.className = "number";
  files.textContent = fileNumber.format(row.files);

  for (const [tool, value] of [["floc", row.rust_ms], ["cloc", row.cloc_ms]]) {
    const cell = tableRow.insertCell();
    cell.className = "number timing";
    cell.textContent = milliseconds.format(value);

    const bar = document.createElement("span");
    bar.className = `time-bar ${tool}`;
    bar.setAttribute("aria-hidden", "true");
    bar.style.setProperty("--elapsed-share", `${100 * (value / longestTime)}%`);
    cell.append(bar);
  }

  table.append(tableRow);
}

function validResult(row) {
  return row
    && typeof row.fixture === "string" && row.fixture.trim()
    && Number.isSafeInteger(row.files) && row.files >= 0
    && Number.isFinite(row.rust_ms) && row.rust_ms >= 0
    && Number.isFinite(row.cloc_ms) && row.cloc_ms >= 0;
}

async function loadBenchmarks() {
  statusMessage.textContent = "Loading benchmark results…";
  statusMessage.hidden = false;

  try {
    const response = await fetch("./results.json");
    if (!response.ok) {
      throw new Error("Benchmark request failed");
    }

    const { rows, environment, methodology } = await response.json();
    if (!Array.isArray(rows) || !rows.every(validResult)) {
      throw new Error("Invalid benchmark results");
    }
    if (rows.length === 0) {
      statusMessage.textContent = "No benchmark results have been published.";
      return;
    }

    const longestTime = rows.reduce((longest, row) => Math.max(longest, row.rust_ms, row.cloc_ms), 1);
    const content = document.createDocumentFragment();
    for (const row of rows) {
      appendBenchmark(content, row, longestTime);
    }
    tableBody.append(content);
    showNote("#benchmark-environment", environment);
    showNote("#benchmark-method", methodology);
    figures.hidden = false;
    statusMessage.hidden = true;
  } catch {
    statusMessage.textContent = "Benchmark results could not load. See the linked report.";
  }
}

loadBenchmarks();
