"use strict";

const exampleSelector = document.querySelector("#example-selector");
const exampleTabs = Array.from(exampleSelector.querySelectorAll("button"));
const examplePanels = exampleTabs.map((tab) => document.getElementById(tab.getAttribute("aria-controls")));

const playback = document.querySelector("#playback");
const motion = matchMedia("(prefers-reduced-motion: no-preference)");
let timer;
let active = 0;

function play(enabled) {
  clearInterval(timer);
  playback.hidden = !motion.matches;
  playback.textContent = enabled ? "Pause" : "Play";
  timer = enabled ? setInterval(() => {
    if (!document.hidden) selectExample((active + 1) % exampleTabs.length, true);
  }, 6000) : null;
}

function selectExample(selectedIndex, automatic = false) {
  if (!automatic) {
    document.querySelector(".stage").removeAttribute("data-paused");
    play(false);
  }
  active = selectedIndex;
  for (const [index, tab] of exampleTabs.entries()) {
    const selected = index === selectedIndex;
    tab.setAttribute("aria-selected", String(selected));
    tab.tabIndex = selected ? 0 : -1;
    examplePanels[index].hidden = !selected;
  }
}

exampleSelector.setAttribute("role", "tablist");
for (const [index, tab] of exampleTabs.entries()) {
  tab.setAttribute("role", "tab");
  tab.addEventListener("click", () => selectExample(index));
  examplePanels[index].setAttribute("role", "tabpanel");
}

exampleSelector.addEventListener("keydown", (event) => {
  const current = exampleTabs.indexOf(event.target);
  const last = exampleTabs.length - 1;
  let next;

  switch (event.key) {
    case "ArrowLeft":
      next = current === 0 ? last : current - 1;
      break;
    case "ArrowRight":
      next = current === last ? 0 : current + 1;
      break;
    case "Home":
      next = 0;
      break;
    case "End":
      next = last;
      break;
    default:
      return;
  }

  event.preventDefault();
  selectExample(next);
  exampleTabs[next].focus();
});

playback.addEventListener("click", () => {
  document.querySelector(".stage").toggleAttribute("data-paused", Boolean(timer));
  play(!timer);
});
motion.addEventListener("change", () => play(motion.matches));
document.querySelector(".stage").addEventListener("focusin", (event) => {
  if (event.target !== playback) play(false);
});
selectExample(0, true);
play(motion.matches);
exampleSelector.hidden = false;

const copyStatus = document.querySelector("#copy-status");
for (const button of document.querySelectorAll(".copy")) {
  const code = button.closest(".command").querySelector("code");
  let resetLabel;

  button.hidden = false;
  button.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(code.textContent);
      button.textContent = "Copied";
      copyStatus.textContent = "Commands copied.";
    } catch {
      const range = document.createRange();
      range.selectNodeContents(code);
      window.getSelection().removeAllRanges();
      window.getSelection().addRange(range);
      button.textContent = "Selected";
      copyStatus.textContent = "Commands selected. Use your system copy shortcut.";
    }

    clearTimeout(resetLabel);
    resetLabel = setTimeout(() => {
      button.textContent = "Copy";
      copyStatus.textContent = "";
    }, 2200);
  });
}
