// A phone plays one thing at a time (sound.rs): each frame says when
// something in it begins to be heard, and stops it when that's in another.
// Something short (a click, a chime) and what's muted don't count.
(() => {
  // Which frame this is: a popup's message can come as its opener's.
  const me = Math.random().toString(36).slice(2);
  const heard = new Set();
  const sounds = (e) => !e.paused && !e.muted && e.volume > 0 && e.duration > 5;
  const look = (ev) => {
    const e = ev.target;
    if (!(e instanceof HTMLMediaElement)) return;
    if (!sounds(e)) return void heard.delete(e);
    if (heard.has(e)) return;
    heard.add(e);
    // A moment later: WebKit announces it first, as what plays (wadd's media.rs).
    setTimeout(() => {
      if (!sounds(e)) return;
      try {
        webkit.messageHandlers.wadbrowserSound.postMessage(me);
      } catch (_) {}
    }, 250);
  };
  for (const t of ['playing', 'pause', 'ended', 'emptied', 'volumechange', 'durationchange']) {
    document.addEventListener(t, look, true);
  }
  // All but `who` is quiet, in the frames under this one too.
  const quiet = (who) => {
    if (who !== me) for (const e of [...heard]) e.pause();
    for (let i = 0; i < frames.length; i++) frames[i].postMessage({ wadbrowserQuiet: who }, '*');
  };
  addEventListener('message', (ev) => {
    const who = ev.data && ev.data.wadbrowserQuiet;
    if (typeof who === 'string') quiet(who);
  });
  window.wadbrowserQuiet = quiet;
})();
