// What a page is told on a phone, before its own scripts (view.rs).
(() => {
  "use strict";
  // WebKitGTK sends touches but says there are no touch points, and, as the
  // compositor's seat has a pointer, that a mouse is what points. Sites that
  // ask (DuckDuckGo) then send a computer's page.
  Object.defineProperty(Navigator.prototype, "maxTouchPoints", { get: () => 5, configurable: true, enumerable: true });
  const yes = "(min-width: 0px)", no = "(max-width: 0px)";
  const ask = window.matchMedia;
  window.matchMedia = function matchMedia(query) {
    return ask.call(this, String(query)
      .replace(/\(\s*(any-)?pointer\s*:\s*coarse\s*\)|\(\s*(any-)?hover\s*:\s*none\s*\)/gi, yes)
      .replace(/\(\s*(any-)?pointer\s*:\s*(fine|none)\s*\)|\(\s*(any-)?hover\s*:\s*hover\s*\)/gi, no));
  };
  // A page that goes takes its text field with it, but the on-screen keyboard
  // is only told when the field lets go: so it does, first.
  const letGo = () => {
    const field = document.activeElement;
    if (field && field !== document.body && field.blur) field.blur();
  };
  addEventListener("submit", (e) => setTimeout(() => { if (!e.defaultPrevented) letGo(); }, 0), true);
  addEventListener("beforeunload", letGo, true);
})();
