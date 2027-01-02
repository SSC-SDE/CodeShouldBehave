'use strict';
function reviewCarousel(root) {
  const slides = root.querySelectorAll('.change-slide');
  const position = root.querySelector('.position');
  let index = 0;
  function move(step) {
    slides[index].hidden = true;
    index = (index + step + slides.length) % slides.length;
    slides[index].hidden = false;
    position.textContent = `${index + 1} of ${slides.length}`;
  }
  for (const button of root.querySelectorAll('[data-step]')) {
    button.addEventListener('click', () => move(Number(button.dataset.step)));
  }
  root.addEventListener('keydown', event => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.target?.closest('.trace, .comparison')) return;
    if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      event.preventDefault();
      move(event.key === 'ArrowLeft' ? -1 : 1);
    }
  });
  let start;
  root.addEventListener('touchstart', event => {
    start = event.touches.length === 1 ? event.touches[0] : null;
  }, {passive:true});
  root.addEventListener('touchend', event => {
    if (!start) return;
    const end = event.changedTouches[0];
    const dx = end.clientX - start.clientX;
    const dy = end.clientY - start.clientY;
    start = null;
    if (Math.abs(dx) > 45 && Math.abs(dx) > Math.abs(dy) * 1.5) move(dx < 0 ? 1 : -1);
  }, {passive:true});
  root.addEventListener('touchcancel', () => { start = null; });
}
document.querySelectorAll('.changes[aria-roledescription="carousel"]').forEach(reviewCarousel);
