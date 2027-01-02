"use strict";
for (const button of document.querySelectorAll("[data-pair]")) {
  const panel = document.getElementById(button.getAttribute("aria-controls"));
  button.addEventListener("click", () => {
    panel.hidden = !panel.hidden;
    button.setAttribute("aria-expanded", String(!panel.hidden));
  });
  panel.querySelector("[data-fold]").addEventListener("click", () => {
    button.click();
    button.focus();
  });
}
