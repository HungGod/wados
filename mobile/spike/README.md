# The look of WadOS on a phone, as a clickable page

A drawing of the phone's interface to agree on before it is built in Rust and GTK. Nothing here ships.

- `python3 -I make.py` builds `out/index.html`, and `out/serve/` for a phone without internet; `--desktop` also writes `WadOS mobile spike.html` to the Desktop.
- `core.js` has the data, gestures and keyboard; `shell.js` Home, all wadspaces, quick settings and lock; `inner.js` a wadspace's own home, apps and switcher; `apps.js` what opens.
- `sh test/start.sh` starts the test browser (image `localhost/spike-chrome:amd64`), then `sh test/go.sh o q` runs checks by letter. They write pictures to a scratch folder named in `test/cdp.mjs`.
