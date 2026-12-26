const select = selector => document.querySelector(selector);
const audio = select('audio');
const record = select('.record');
const stage = select('.stage');
const label = select('.label');
const needle = select('.pickup');
const arm = select('.arm');
const range = select('.wave input');
const toggle = select('.toggle');
const mute = select('.mute');
const volume = select('.volume');
const percent = select('.percent');
const wave = select('.wave');
const cue = select('.cue');
const current = select('.now');
const canvas = select('.wave canvas');
const context = canvas.getContext('2d');
const reduce = matchMedia('(prefers-reduced-motion: reduce)');
const saveData = navigator.connection?.saveData;
const duration = 32;
let turntable;
let visible = true;
let frame;
let drag;
let bars = [];

function prepareWave() {
  const scale = Math.min(window.devicePixelRatio, 2);
  canvas.width = canvas.clientWidth * scale;
  canvas.height = canvas.clientHeight * scale;
  context.setTransform(scale, 0, 0, scale, 0, 0);
  const count = Math.min(peaks.length, Math.floor(canvas.clientWidth / 4));
  bars = Array.from({length: count}, (_, index) => {
    const start = Math.floor(index * peaks.length / count);
    const end = Math.floor((index + 1) * peaks.length / count);
    return 3 + Math.max(...peaks.slice(start, end)) * .39;
  });
  render();
}

function drawWave(progress) {
  const width = canvas.clientWidth;
  const height = canvas.clientHeight;
  const step = width / bars.length;
  context.clearRect(0, 0, width, height);
  bars.forEach((value, index) => {
    context.fillStyle = index < progress * bars.length ? '#ff4b27' : '#b6aba0';
    context.fillRect(index * step, (height - value) / 2, step * .54, value);
  });
  context.fillStyle = '#ff4b27';
  context.fillRect((width - 2) * progress, 1, 2, height - 2);
}

function timestamp(time) {
  return '0:' + String(Math.floor(time)).padStart(2, '0');
}

function render() {
  const time = Math.min(duration, audio.currentTime);
  const progress = time / duration;
  const clock = timestamp(time);
  if (clock !== current.textContent) {
    current.textContent = clock;
    range.setAttribute('aria-valuetext', clock + ' of 0:32');
  }
  range.value = time;
  const angle = reduce.matches || saveData ? 9 : 9 + time * 90;
  label.style.transform = 'rotate(' + angle + 'deg)';
  arm.style.setProperty('--arm', progress * 25 + 'deg');
  turntable?.playhead(angle, progress);
  drawWave(progress);
}

function tick() {
  render();
  if (!audio.paused && visible && !document.hidden && !reduce.matches && !saveData) {
    frame = requestAnimationFrame(tick);
  }
}

function refresh() {
  cancelAnimationFrame(frame);
  const playing = !audio.paused;
  const action = playing ? 'Pause Hope by Tobu' : 'Play Hope by Tobu';
  toggle.setAttribute('aria-label', action);
  record.setAttribute('aria-pressed', playing);
  record.setAttribute('aria-label', action + '. Drag the record to seek.');
  document.body.classList.toggle('playing', playing);
  tick();
}

async function play() {
  select('.notice').textContent = '';
  try {
    if (audio.error) audio.load();
    if (gain?.context.state === 'suspended') gain.context.resume();
    await audio.play();
  } catch (error) {
    if (error.name !== 'AbortError') select('.notice').textContent = 'Audio unavailable. Press play to retry.';
  }
}

function togglePlayback() {
  if (audio.paused) play();
  else audio.pause();
}

function seek(time) {
  audio.currentTime = Math.max(0, Math.min(duration, time));
  render();
}

new ResizeObserver(prepareWave).observe(canvas);
new IntersectionObserver(([entry]) => {
  visible = entry.isIntersecting;
  refresh();
}).observe(select('.opening'));
document.addEventListener('visibilitychange', refresh);
reduce.addEventListener('change', refresh);
audio.addEventListener('timeupdate', () => {
  if (visible && (audio.paused || reduce.matches || saveData)) render();
});
for (const event of ['play', 'pause', 'ended', 'loadedmetadata']) audio.addEventListener(event, refresh);
toggle.addEventListener('click', togglePlayback);
record.addEventListener('click', event => {
  if (!event.detail) togglePlayback();
});
function showCue(fraction) {
  cue.textContent = timestamp(fraction * duration);
  cue.style.left = 7 + fraction * (range.clientWidth - 14) + 'px';
  wave.classList.add('preview');
}

let scrubbing = false;
let replay = false;
range.addEventListener('pointerdown', event => {
  if (!event.isPrimary || event.button !== 0) return;
  scrubbing = true;
  replay = !audio.paused;
  audio.pause();
  range.setPointerCapture(event.pointerId);
  showCue(range.valueAsNumber / duration);
});
range.addEventListener('pointermove', event => {
  if (scrubbing) return;
  const x = event.clientX - range.getBoundingClientRect().left - 7;
  showCue(clamp(x / (range.clientWidth - 14)));
});
range.addEventListener('input', () => {
  seek(range.valueAsNumber);
  if (scrubbing) showCue(range.valueAsNumber / duration);
});
range.addEventListener('pointerleave', () => {
  if (!scrubbing) wave.classList.remove('preview');
});
range.addEventListener('lostpointercapture', () => {
  scrubbing = false;
  wave.classList.remove('preview');
  if (replay && audio.currentTime < duration) play();
  replay = false;
});

let lastLevel = 100;
let gain;
function setLevel(level) {
  const value = level / 100;
  audio.volume = value;
  // Mobile Safari can reserve media element volume for the hardware buttons.
  if (!gain && Math.abs(audio.volume - value) > .001 && window.AudioContext && location.protocol !== 'file:') {
    const mixer = new AudioContext();
    gain = mixer.createGain();
    mixer.createMediaElementSource(audio).connect(gain).connect(mixer.destination);
    mixer.resume();
  }
  if (gain) gain.gain.value = value;
}
function updateVolume() {
  const level = audio.muted ? 0 : Math.round((gain?.gain.value ?? audio.volume) * 100);
  if (level > 0) lastLevel = level;
  volume.value = level;
  percent.textContent = level + '%';
  volume.setAttribute('aria-valuetext', percent.textContent);
  volume.style.setProperty('--level', percent.textContent);
  mute.setAttribute('aria-pressed', audio.muted);
  mute.setAttribute('aria-label', audio.muted ? 'Unmute' : 'Mute');
}
volume.addEventListener('input', () => {
  const level = volume.valueAsNumber;
  setLevel(level);
  audio.muted = level === 0;
  updateVolume();
});
mute.addEventListener('click', () => {
  if (audio.muted) setLevel(lastLevel);
  audio.muted = !audio.muted;
  updateVolume();
});
audio.addEventListener('volumechange', updateVolume);
updateVolume();

// The label rotates once per four seconds of the preview.
function angleAt(event) {
  const center = select('.spindle').getBoundingClientRect();
  return Math.atan2(event.clientY - center.y - center.height / 2, event.clientX - center.x - center.width / 2);
}

function startDrag(event) {
  if (event.button !== 0 || !event.isPrimary) return;
  event.currentTarget.setPointerCapture(event.pointerId);
  drag = {
    id: event.pointerId, x: event.clientX, y: event.clientY, angle: angleAt(event),
    needle: event.currentTarget === needle, moved: false, playing: !audio.paused,
    start: audio.currentTime, width: stage.offsetWidth
  };
}

function moveDrag(event) {
  if (!drag || event.pointerId !== drag.id) return;
  const dx = event.clientX - drag.x;
  const dy = event.clientY - drag.y;
  if (!drag.moved && Math.hypot(dx, dy) < 4) return;
  if (!drag.moved) audio.pause();
  drag.moved = true;
  if (drag.needle) {
    seek(drag.start - dx * duration / (drag.width * .23));
  } else {
    const angle = angleAt(event);
    const delta = angle - drag.angle;
    const rotation = Math.atan2(Math.sin(delta), Math.cos(delta));
    seek(audio.currentTime + rotation * 2 / Math.PI);
    drag.angle = angle;
  }
}

function endDrag(event) {
  if (!drag || event.pointerId !== drag.id) return;
  const { moved, playing } = drag;
  drag = null;
  if (moved && playing && audio.currentTime < duration) play();
  if (!moved && event.type === 'pointerup') togglePlayback();
}
for (const element of [record, needle]) {
  element.addEventListener('pointerdown', startDrag);
  element.addEventListener('pointermove', moveDrag);
  element.addEventListener('pointerup', endDrag);
  element.addEventListener('lostpointercapture', endDrag);
}

select('.hero').addEventListener('pointermove', event => {
  if (event.pointerType !== 'mouse' || drag || reduce.matches || saveData) return;
  stage.style.setProperty('--yaw', (event.clientX / innerWidth - .5) * 15 + 'deg');
  stage.style.setProperty('--pitch', (event.clientY / innerHeight - .5) * 12 + 'deg');
});
select('.hero').addEventListener('pointerleave', () => {
  stage.style.removeProperty('--yaw');
  stage.style.removeProperty('--pitch');
});
const screenShot = select('.screen');
const hero = select('.hero');
const words = select('.words');
const lines = words.querySelectorAll('h2 span');
const pair = select('.pair');
const title = select('h1');
const transport = select('.transport');
const grooves = select('.grooves');
const clamp = value => Math.min(1, Math.max(0, value));
function smoothStep(value) {
  const t = clamp(value);
  return t * t * (3 - 2 * t);
}
let flight;
let pending = false;
let entrance;
let armEntrance;

// Center and radius of the Blue Hour artwork in the 960 × 540 reference.
const cover = { x: 793, y: 356, radius: 256, label: 127 };
function measureStory() {
  const app = screenShot.getBoundingClientRect();
  const bounds = hero.getBoundingClientRect();
  const unit = app.width / 960;
  const style = getComputedStyle(stage);
  const x = parseFloat(style.left) + bounds.left;
  const y = parseFloat(style.top) + bounds.top;
  const targetY = app.top + cover.y * unit;
  const playerTop = select('#player').getBoundingClientRect().top + scrollY;
  const end = Math.min(playerTop * .95, targetY + scrollY - innerHeight * .48);
  const start = Math.min(innerHeight * .08, end * .1);
  flight = {
    x: app.left + cover.x * unit - x,
    y: targetY - y,
    scale: 2 * cover.radius * unit / parseFloat(style.width),
    start, end,
    land: end - Math.min((end - start) * .32, innerHeight * .18),
    animate: app.top + scrollY >= innerHeight && targetY + scrollY - end < innerHeight * .75,
    lyrics: words.offsetTop + words.offsetHeight / 2,
    library: pair.getBoundingClientRect().top + scrollY + pair.offsetHeight / 2
  };
  scrollPose();
}

function scrollPose() {
  pending = false;
  const moving = !reduce.matches && !saveData;
  const y = scrollY;
  const height = innerHeight;
  const animate = moving && flight.animate;
  const t = animate ? clamp((y - flight.start) / (flight.land - flight.start)) : 0;
  const travel = smoothStep(t);
  const reveal = animate ? clamp((y - flight.land) / (flight.end - flight.land)) : 1;
  if ((t > 0 || !moving) && entrance) {
    entrance.cancel();
    armEntrance.cancel();
    entrance = null;
  }
  const scale = 1 + (flight.scale - 1) * travel;
  const dx = flight.x * smoothStep((t - .18) / .82);
  const dy = flight.y * (t + t * t * (1 - t));
  stage.classList.toggle('moving', t > 0);
  stage.classList.toggle('away', t > .25);
  stage.inert = t > .25;
  stage.style.transform = `translate(-50%,-50%) translate3d(${dx}px,${dy}px,0) scale(${scale})`;
  stage.style.visibility = animate && reveal === 1 ? 'hidden' : '';
  stage.style.opacity = animate ? 1 - smoothStep(reveal / .75) : 1;
  stage.style.setProperty('--flat', 1 - travel);
  stage.style.setProperty('--lift', clamp(1 - t * 3));
  grooves.style.rotate = 180 * travel + 'deg';
  transport.style.setProperty('--shade', clamp(t * 12));
  hero.style.setProperty('--shade', smoothStep(t * 5));
  title.style.translate = '0 ' + t * -110 + 'px';
  // Reveal the controls first. The screenshot's grooves meet the moving
  // record at full radius, then the cover replaces the pressing in place.
  const landing = smoothStep((t - .6) / .4);
  const labelRadius = .38 + (cover.label / cover.radius - .38) * landing;
  label.style.scale = labelRadius / .38;
  record.style.setProperty('--landing', landing);
  turntable?.pose(t, labelRadius, reveal, landing);
  // The photo crops the record at its right and bottom edges.
  const crop = smoothStep((t - .83) / .17);
  const right = (cover.x + cover.radius - 960) / (2 * cover.radius);
  const bottom = (cover.y + cover.radius - 540) / (2 * cover.radius);
  stage.style.clipPath = crop ? `inset(0 ${100 * right * crop}% ${100 * bottom * crop}% 0)` : '';
  const wipe = smoothStep((t - .4) / .6);
  const boundary = -16 + 69 * wipe + 49 * smoothStep(reveal / .58);
  screenShot.style.maskImage = animate && boundary < 100
    ? `linear-gradient(90deg, black ${boundary}%, transparent ${boundary + 16}%)`
    : '';

  const progress = clamp((y + height - flight.lyrics) / height);
  words.style.setProperty('--drift', moving ? 18 * (progress - .5) + '%' : '0');
  lines.forEach((line, i) => {
    const fill = moving ? clamp(progress * 5 - i + .25) : 1;
    line.style.setProperty('--fill', 100 * fill + '%');
  });
  const fan = moving ? clamp((y + height - flight.library) / height) - .5 : 0;
  pair.style.setProperty('--fan', fan * 14 + '%');
}
window.addEventListener('scroll', () => {
  if (!pending) requestAnimationFrame(scrollPose);
  pending = true;
}, { passive:true });
const layout = new ResizeObserver(measureStory);
for (const element of [hero, screenShot, stage, words, pair]) layout.observe(element);
measureStory();
reduce.addEventListener('change', measureStory);
if (!reduce.matches && !saveData && scrollY === 0) {
  title.querySelectorAll('span').forEach((part, index) => {
    part.animate([{clipPath:'inset(100% 0 0)',translate:'0 12%'},{clipPath:'inset(0)',translate:'0 0'}],
      {delay:index * 90,duration:620,fill:'backwards',easing:'cubic-bezier(.22,.74,.22,1)'});
  });
  entrance = select('.assembly').animate([
    {opacity:0, translate:'0 28%', rotate:'-30deg'},
    {opacity:1, translate:'0 0', rotate:'0deg'}
  ], {duration:850,easing:'cubic-bezier(.2,.75,.18,1)'});
  armEntrance = arm.animate([{translate:'8% -28% 130px'}, {translate:'0 0 0'}],
    {delay:200,duration:840,fill:'backwards',easing:'cubic-bezier(.2,.75,.18,1)'});
}

const film = select('dialog');
const video = select('dialog video');
const trailer = select('.reel video');
const watch = select('.watch');
watch.addEventListener('pointerenter', () => {
  if (!reduce.matches && !saveData) trailer.play().catch(() => {});
});
watch.addEventListener('pointerleave', () => trailer.pause());
let resume = false;
watch.addEventListener('click', () => {
  trailer.pause();
  resume = !audio.paused;
  audio.pause();
  film.showModal();
  video.muted = audio.muted;
  video.play().catch(() => video.controls = true);
});
select('.close').addEventListener('click', () => film.close());
film.addEventListener('click', event => {
  if (event.target === film) film.close();
});
film.addEventListener('close', () => {
  video.pause();
  if (resume) play();
});
const menu = select('.menu');
function showMenu(open) {
  menu.setAttribute('aria-expanded', open);
  if (open) select('nav a').focus();
}
menu.addEventListener('click', () => showMenu(menu.getAttribute('aria-expanded') !== 'true'));
document.addEventListener('click', event => {
  if (!menu.contains(event.target)) showMenu(false);
});
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && menu.getAttribute('aria-expanded') === 'true') {
    showMenu(false);
    menu.focus();
  }
});
const choices = document.querySelectorAll('.choices button');
const phones = document.querySelectorAll('.phone-stage img');
const gallery = select('.phone-stage');
let swipe;
let didSwipe = false;
function choose(index) {
  choices.forEach((option, i) => {
    option.setAttribute('aria-pressed', index === i);
    phones[i].classList.toggle('selected', index === i);
    phones[i].style.setProperty('--distance', i - index);
  });
}
choices.forEach((option, index) => {
  option.addEventListener('click', () => choose(index));
  phones[index].addEventListener('click', () => {
    if (!didSwipe) choose(index);
  });
});
gallery.addEventListener('pointerdown', event => {
  if (!event.isPrimary) return;
  didSwipe = false;
  swipe = event.clientX;
});
gallery.addEventListener('pointercancel', () => swipe = undefined);
gallery.addEventListener('pointerup', event => {
  if (swipe === undefined) return;
  const dx = event.clientX - swipe;
  swipe = undefined;
  if (Math.abs(dx) < 36) return;
  didSwipe = true;
  const index = [...phones].findIndex(phone => phone.classList.contains('selected'));
  choose(Math.min(phones.length - 1, Math.max(0, index - Math.sign(dx))));
});
choose(0);
