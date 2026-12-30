// On a phone the browser's bar is out of the way while a page is read, and
// back when it's scrolled up (view.rs; in the browser's own world, so a page
// can neither see it nor call it).
(() => {
  "use strict";
  const FAR = 24, NEAR = 12, LEFT = 160;
  const last = new WeakMap();
  // Said again now and then: the browser shows its bar by itself too (another tab, a page that comes).
  let said = true, at = 0;
  const say = (on) => {
    const now = performance.now();
    if (said === on && now - at < 400) return;
    said = on;
    at = now;
    webkit.messageHandlers.wadbrowserBar.postMessage(on);
  };
  addEventListener("scroll", (e) => {
    const el = e.target === document ? document.scrollingElement : e.target;
    // Only what fills most of the screen counts as the page (some sites scroll a box of their own).
    if (!el || !el.clientHeight || el.clientHeight < innerHeight * 0.6) return;
    const y = el.scrollTop, high = el === document.scrollingElement ? innerHeight : el.clientHeight;
    const was = last.get(el);
    // The bar coming or going changes the page's height, which can scroll it: that isn't a finger.
    if (!was || was.high !== high) return void last.set(el, { y, high, from: y });
    // Where it last turned round.
    if ((y - was.y) * (was.y - was.from) < 0) was.from = was.y;
    was.y = y;
    if (y <= 0) say(true);
    else if (was.from - y > NEAR) say(true);
    // With little left to read the bar stays, or the end of the page would jump.
    else if (y - was.from > FAR && y > 40 && el.scrollHeight - high - y > LEFT) say(false);
  }, { capture: true, passive: true });
})();
