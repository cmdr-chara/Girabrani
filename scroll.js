(() => {
  const root = document.documentElement;
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  const forced = matchMedia('(forced-colors: active)');
  const fader = document.createElement('input');
  fader.type = 'range';
  fader.className = 'scroll-fader';
  fader.setAttribute('aria-label', 'Page position');
  fader.step = 1;
  document.body.append(fader);

  let limit = 0;
  let target = 0;
  let frame = 0;
  let lastFrame = 0;
  let position = 0;
  let journey;

  function sync() {
    fader.value = scrollY;
    const percent = limit ? Math.round(Number(fader.value) * 100 / limit) : 0;
    fader.setAttribute('aria-valuetext', percent + '%');
  }

  function measure() {
    limit = Math.max(0, root.scrollHeight - root.clientHeight);
    target = Math.min(target, limit);
    fader.max = limit;
    fader.hidden = !limit || forced.matches;
    root.classList.toggle('custom-scroll', !fader.hidden);
    sync();
  }

  function stop() {
    cancelAnimationFrame(frame);
    frame = 0;
    journey = null;
  }

  function move(y) {
    window.scrollTo({ top: y, behavior: 'instant' });
  }

  function glide(now) {
    // Keep native navigation, focus changes and history restoration in control.
    if (Math.abs(scrollY - position) > 1 || document.querySelector('dialog[open]')) {
      stop();
      return;
    }
    const elapsed = Math.max(1, now - lastFrame);
    lastFrame = now;
    if (journey) {
      const t = Math.min(1, Math.max(0, (now - journey.start) / journey.duration));
      const progress = t * t * (3 - 2 * t);
      position = journey.from + (target - journey.from) * progress;
    } else {
      position += (target - position) * (1 - Math.exp(-elapsed / 76));
    }
    if (Math.abs(target - position) < .6) {
      move(target);
      stop();
      return;
    }
    move(position);
    frame = requestAnimationFrame(glide);
  }

  function wheel(event) {
    if (event.defaultPrevented || !event.cancelable || reduced.matches || forced.matches ||
        event.ctrlKey || event.metaKey || event.shiftKey || event.altKey ||
        Math.abs(event.deltaX) >= Math.abs(event.deltaY) || document.querySelector('dialog[open]')) return;
    const unit = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? innerHeight : 1;
    const delta = event.deltaY * unit;
    if (journey) stop();
    if (!frame) position = target = scrollY;
    if ((target - position) * delta < 0) target = position;
    target = Math.max(0, Math.min(limit, target + delta));
    if (position === target) return;
    event.preventDefault();
    if (!frame) {
      lastFrame = performance.now();
      frame = requestAnimationFrame(glide);
    }
  }

  document.addEventListener('click', event => {
    const link = event.target.closest('a[href^="#"]');
    if (!link?.hash || event.defaultPrevented || reduced.matches || forced.matches ||
        event.button || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
    const section = document.getElementById(link.hash.slice(1));
    if (!section) return;
    event.preventDefault();
    stop();
    if (location.hash !== link.hash) history.pushState(null, '', link.hash);
    if (!section.hasAttribute('tabindex')) {
      section.tabIndex = -1;
      section.addEventListener('blur', () => section.removeAttribute('tabindex'), { once: true });
    }
    section.focus({ preventScroll: true });
    position = scrollY;
    target = Math.min(limit, Math.max(0, section.getBoundingClientRect().top + scrollY));
    journey = {
      from: position,
      start: performance.now(),
      duration: Math.min(1150, 360 + Math.abs(target - position) * .13)
    };
    frame = requestAnimationFrame(glide);
  });

  fader.addEventListener('input', () => move(Number(fader.value)));
  fader.addEventListener('keydown', event => {
    const steps = { ArrowUp: -40, ArrowDown: 40, PageUp: -innerHeight * .9, PageDown: innerHeight * .9 };
    if (!Object.hasOwn(steps, event.key)) return;
    event.preventDefault();
    move(scrollY + steps[event.key]);
  });
  for (const type of ['pointerdown', 'keydown', 'touchstart', 'pagehide', 'hashchange']) {
    window.addEventListener(type, stop, { passive: true, capture: true });
  }
  reduced.addEventListener('change', stop);
  forced.addEventListener('change', measure);
  window.addEventListener('scroll', sync, { passive: true });
  window.addEventListener('resize', measure);
  new ResizeObserver(measure).observe(document.body);
  window.addEventListener('wheel', wheel, { passive: false });
  measure();
})();
