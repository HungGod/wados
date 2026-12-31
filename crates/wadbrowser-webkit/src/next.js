// On YouTube's page for phones the system's next and previous do nothing on
// the first video (it takes them away, while WebKit goes on saying they're
// there), and on those after it they leave the playlist for what it
// recommends. Here they press the page's own buttons, which know the playlist
// (view.rs).
(() => {
  "use strict";
  if (location.hostname !== "m.youtube.com" || !window.MediaSession) return;
  // What the page would have them do.
  const its = { __proto__: null };
  const again = () => {
    for (const v of document.querySelectorAll("video")) v.currentTime = 0;
  };
  // The one beside this one in the playlist that's shown.
  const beside = (way) => {
    const now = new URLSearchParams(location.search);
    const all = [...document.querySelectorAll('a[href*="list="][href*="index="]')]
      .map((a) => ({ a, q: new URL(a.href).searchParams }))
      .filter((l) => l.q.get("list") === now.get("list"));
    const at = all.find((l) => l.q.get("v") === now.get("v"));
    const to = at && String(Number(at.q.get("index")) + (way ? 1 : -1));
    return all.find((l) => l.q.get("index") === to)?.a;
  };
  const press = (way, tries) => {
    // Previous, and next: by their place, as their names are in the page's language.
    const b = document.querySelectorAll(".player-middle-controls-prev-next-button");
    if (b.length === 2 && b[way].getAttribute("aria-disabled") !== "true") return b[way].click();
    // Nothing is before it: from its beginning.
    if (b.length === 2 && !way) return again();
    // They're gone for a moment while the next one comes.
    const a = beside(way);
    if (a) return a.click();
    if (tries > 0) return void setTimeout(press, 300, way, tries - 1);
    const f = its[way ? "nexttrack" : "previoustrack"];
    if (f) f({ action: way ? "nexttrack" : "previoustrack" });
    else if (!way) again();
  };
  const own = { __proto__: null, previoustrack: () => press(0, 10), nexttrack: () => press(1, 10) };
  const set = MediaSession.prototype.setActionHandler;
  MediaSession.prototype.setActionHandler = function setActionHandler(what, f) {
    if (!own[what]) return set.call(this, what, f);
    its[what] = f;
    return set.call(this, what, own[what]);
  };
})();
