/*
 * Draws the tray icon at a real pixel size (16, 20, 24 or 32), the way the program does: each size drawn for its own
 * grid rather than scaled, so edges and digits stay sharp. The program follows these rules; components.html shows them.
 *
 * drawTrayIcon(canvas, {
 *   size: 16 | 20 | 24 | 32,
 *   shows: 'mouse' | 'battery' | 'number' | 'mouse-battery' | 'stage' | 'stage-battery',
 *   color: '#ffffff' on a dark taskbar, '#000000' on a light one; in high contrast the color Windows names for words,
 *   mark: { low, away, sign }     the colors of the two marks and of the sign in them; by default TRAY_MARKS,
 *   battery: 0..100, stage: 1..5,
 *   badge: null | 'low' | 'unreachable',
 *   contrast: true in Windows' high contrast,
 * })
 */

// The only colors of the tray icon beside white and black. In high contrast they are the mode's own two.
const TRAY_MARKS = { low: '#f5a524', away: '#9aa0aa', sign: '#111111' };

// Digits are bars on whole pixels, about 0.7 of the icon high at every size, so that they are sharp and as large as two of
// them fit side by side: [width, height, thickness of a bar, gap between two digits, height of two digits above a mark].
const DIGIT = { 16: [6, 11, 2, 2, 10], 20: [8, 14, 2, 2, 12], 24: [10, 17, 3, 2, 14], 32: [13, 22, 4, 3, 20] };
// One digit with the icon to itself can be larger: [width, height, thickness].
const LONE_DIGIT = { 16: [8, 12, 2], 20: [10, 15, 3], 24: [12, 18, 3], 32: [16, 24, 4] };

// Which bars a digit has: a top, b upper right, c lower right, d bottom, e lower left, f upper left, g middle.
const BARS = { 0: 'abcdef', 2: 'abged', 3: 'abgcd', 4: 'fgbc', 5: 'afgcd', 6: 'afgedc', 7: 'abc', 8: 'abcdefg', 9: 'abcdfg' };

// One digit as rows of pixels, true where it is lit. They are filled one by one: bars laid over each other would show
// where they cross when the icon is drawn hollow.
function digitPixels(digit, w, h, t) {
  const upper = Math.floor((h - 3 * t) / 2), middle = t + upper, low = h - t; // the middle bar begins at `middle`
  const lit = Array.from({ length: h }, () => new Array(w).fill(false));
  const fill = (x, y, wide, high, on = true) => { for (let r = y; r < y + high; r++) for (let c = x; c < x + wide; c++) lit[r][c] = on; };
  if (digit === '1') { // a stem on a foot, with its flag
    const stem = Math.floor((w - t) / 2);
    fill(stem, 0, t, h); fill(0, low, w, t); fill(stem - t + 1, t - 1, t - 1, t);
  } else {
    const bars = BARS[digit], has = (one) => bars.includes(one);
    if (has('a')) fill(0, 0, w, t);
    if (has('g')) fill(0, middle, w, t);
    if (has('d')) fill(0, low, w, t);
    if (has('f')) fill(0, 0, t, middle + t);
    if (has('b')) fill(w - t, 0, t, middle + t);
    if (has('e')) fill(0, middle, t, h - middle);
    if (has('c')) fill(w - t, middle, t, h - middle);
    // Corners where two bars meet are rounded, or a small 0, 6, 8 and 9 look alike.
    const cut = Math.floor(t / 2);
    for (let n = 0; n < cut; n++) {
      if (has('a') && has('f')) fill(0, n, cut - n, 1, false);
      if (has('a') && has('b')) fill(w - cut + n, n, cut - n, 1, false);
      if (has('d') && has('e')) fill(0, h - 1 - n, cut - n, 1, false);
      if (has('d') && has('c')) fill(w - cut + n, h - 1 - n, cut - n, 1, false);
    }
    // The waist: without it a 3 is hard to tell from a 9 cut short, and an 8 from a 0.
    const [from, rows] = t > 2 ? [middle + 1, t - 2] : [middle, t];
    if (digit === '3' || digit === '8') fill(w - 1, from, 1, rows, false);
    if (digit === '8') fill(0, from, 1, rows, false);
  }
  return lit;
}

// The mouse, drawn for each size: # is lit, | is the line between its two buttons, which a hollow mouse does not have.
// The one of 16 is doubled at 32.
const MOUSE = {
  16: ['..###..', '.#.|.#.', '#..|..#', '#..|..#', '#######', '#.....#', '#.....#', '#.....#', '#.....#', '#.....#', '#.....#', '.#...#.',
    '..###..'],
  20: ['..#####..', '.#..|..#.', '#...|...#', '#...|...#', '#...|...#', '#...|...#', '#########', '#.......#', '#.......#', '#.......#',
    '#.......#', '#.......#', '#.......#', '#.......#', '.#.....#.', '..#####..'],
  24: ['....####....', '..########..', '.###.||.###.', '.##..||..##.', '##...||...##', '##...||...##', '##...||...##', '############',
    '############', '##........##', '##........##', '##........##', '##........##', '##........##', '##........##', '##........##',
    '.##......##.', '.###....###.', '..########..', '....####....'],
};
// Where it stands: [left when it is alone, left beside a battery, top].
const MOUSE_AT = { 16: [5, 2, 2], 20: [6, 2, 2], 24: [6, 2, 2], 32: [9, 4, 3] };

// The batteries: [left, top, width, height] of the body, then of its tip. They touch and never lie over each other.
const BATTERY_WIDE = { 16: [[1, 5, 13, 7], [14, 7, 1, 3]], 20: [[1, 6, 16, 9], [17, 9, 1, 3]], 24: [[1, 7, 20, 11], [21, 10, 2, 5]], 32: [[2, 9, 26, 14], [28, 13, 2, 6]] };
const BATTERY_SLIM = { 16: [[11, 2, 4, 12], [12, 1, 2, 1]], 20: [[14, 3, 5, 15], [15, 2, 3, 1]], 24: [[17, 3, 6, 18], [18, 1, 4, 2]], 32: [[22, 4, 8, 24], [24, 2, 4, 2]] };

// The sign of the low battery mark by the mark's radius: two pixels wide, on whole pixels, so it is never blurred.
const LOW_SIGN = { 3: [1, 2, 4, 1], 4: [1, 3, 5, 2], 5: [1, 5, 7, 2], 6: [2, 5, 8, 2] };

const markRadius = (n) => Math.max(3, Math.round(n * 0.19));

function drawTrayIcon(canvas, o) {
  const n = o.size, k = n / 16; // k: pixels per unit of the 16-unit design grid
  canvas.width = n; canvas.height = n;
  const ctx = canvas.getContext('2d');
  ctx.clearRect(0, 0, n, n);
  const marks = o.mark ?? TRAY_MARKS;
  const hollow = o.badge === 'unreachable';
  const line = Math.max(1, Math.round(k)); // stroke width in real pixels

  function mouse(beside) {
    const [alone, left, top] = MOUSE_AT[n], x = beside ? left : alone, scale = n === 32 ? 2 : 1;
    ctx.fillStyle = o.color;
    MOUSE[n / scale].forEach((row, r) => [...row].forEach((one, c) => {
      if (one === '#' || (one === '|' && !hollow)) ctx.fillRect(x + c * scale, top + r * scale, scale, scale);
    }));
  }
  function battery([[x, y, w, h], tip], gap, share) { // the outline, its tip, and the fill `gap` inside the outline
    ctx.strokeStyle = o.color; ctx.fillStyle = o.color; ctx.lineWidth = line;
    ctx.strokeRect(x + line / 2, y + line / 2, w - line, h - line);
    ctx.fillRect(...tip);
    if (!hollow) share(x + line + gap, y + line + gap, w - 2 * (line + gap), h - 2 * (line + gap), Math.min(100, o.battery) / 100);
  }
  const wide = () => battery(BATTERY_WIDE[n], line, (x, y, w, h, full) => ctx.fillRect(x, y, Math.round(w * full), h));
  // Too narrow for a gap: its fill touches the outline.
  const slim = () => battery(BATTERY_SLIM[n], 0, (x, y, w, h, full) => { const high = Math.round(h * full); ctx.fillRect(x, y + h - high, w, high); });
  // Digits in the middle of the column x0 .. x0 + w. Beside a mark one digit keeps its height and moves to the left if it
  // must; two digits stand at the top and are a little less high, so that the mark takes no bar from the second one.
  function digits(text, x0, w) {
    const two = text.length > 1, [, , , gap, above] = DIGIT[n];
    const [across, high, bar] = !two && w === 16 ? LONE_DIGIT[n] : DIGIT[n];
    const h = o.badge && two ? above : high, all = text.length * across + (text.length - 1) * gap;
    let x = Math.floor((x0 + w / 2) * k - all / 2);
    if (o.badge && !two) x = Math.min(x, n - 2 * markRadius(n) - 1 - across);
    const y = o.badge && two ? 0 : Math.floor((n - h) / 2);
    ctx.fillStyle = o.color;
    for (const ch of text) {
      digitPixels(ch, across, h, bar).forEach((row, r) => row.forEach((on, c) => { if (on) ctx.fillRect(x + c, y + r, 1, 1); }));
      x += across + gap;
    }
  }

  // In high contrast fainter would be a third color: there the mark says it, and the hollow shape.
  ctx.globalAlpha = hollow && !o.contrast ? 0.55 : 1;
  switch (o.shows) {
    case 'mouse': mouse(false); break;
    case 'battery': wide(); break;
    case 'number': if (o.battery >= 100) wide(); else digits(String(Math.round(o.battery)), 0, 16); break;
    case 'mouse-battery': mouse(true); slim(); break;
    case 'stage': digits(String(o.stage), 0, 16); break;
    case 'stage-battery': digits(String(o.stage), 0, 10.5); slim(); break;
  }
  ctx.globalAlpha = 1;

  // badges: a small mark in the bottom-right corner, cut out of the icon
  if (o.badge) {
    const r = markRadius(n), cx = n - r, cy = n - r;
    ctx.globalCompositeOperation = 'destination-out';
    ctx.beginPath(); ctx.arc(cx, cy, r + 1, 0, Math.PI * 2); ctx.fill();
    ctx.globalCompositeOperation = 'source-over';
    ctx.fillStyle = o.badge === 'low' ? marks.low : marks.away;
    ctx.beginPath(); ctx.arc(cx, cy, r, 0, Math.PI * 2); ctx.fill();
    ctx.fillStyle = marks.sign;
    if (o.badge === 'low') { // an exclamation mark: [top of the bar, its height, top of the dot, its height], in pixels
      const [bar, barHeight, dot, dotHeight] = LOW_SIGN[r];
      ctx.fillRect(cx - 1, cy - r + bar, 2, barHeight);
      ctx.fillRect(cx - 1, cy - r + dot, 2, dotHeight);
    } else { // a dash: "can't reach"
      const half = r < 5 ? 2 : 3;
      ctx.fillRect(cx - half, cy - 1, 2 * half, 2);
    }
  }
}
