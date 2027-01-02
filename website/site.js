"use strict";
const frame = document.querySelector("#report iframe");
const picker = document.querySelector("header select");

function applyTheme() {
  document.body.dataset.theme = picker.value;
  const theme = frame.contentDocument?.querySelector("#review-theme");
  if (theme) {
    theme.value = picker.value;
    theme.dispatchEvent(new Event("change", { bubbles: true }));
  }
}

function connect() {
  const doc = frame.contentDocument;
  const review = doc?.querySelector("#view-overview");
  if (!review || review.dataset.connected) return;
  review.dataset.connected = "true";
  doc.documentElement.classList.add("embedded");
  applyTheme();
  const fit = () => {
    frame.style.height = `${Math.ceil(review.getBoundingClientRect().bottom + frame.contentWindow.scrollY + 2)}px`;
  };
  new ResizeObserver(fit).observe(review);
  fit();
  for (const link of doc.querySelectorAll(".toc a")) {
    link.addEventListener("click", (event) => {
      event.preventDefault();
      const section = doc.querySelector(link.hash);
      section.focus({ preventScroll: true });
      window.scrollBy(
        0,
        frame.getBoundingClientRect().top +
          section.getBoundingClientRect().top -
          90,
      );
      doc.querySelector(".toc [aria-current]")?.removeAttribute("aria-current");
      link.setAttribute("aria-current", "location");
    });
  }
}

picker.addEventListener("change", applyTheme);
frame.addEventListener("load", connect);
connect();
