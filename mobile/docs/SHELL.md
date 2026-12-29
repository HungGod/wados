# The shell: `apps/wados-phone`

One GTK program that's also the Wayland compositor for the apps (with [Smithay](https://github.com/Smithay/smithay)). An app's window is a picture in the same scene as Home and the cards, so it moves and shrinks under the finger with them.

It runs full screen on labwc, which handles the panel. An ordinary wlroots or Smithay compositor with the shell as a separate program was the other choice.

**For:** cards, menus and windows move as one; it's the approved design as drawn; it runs in a window on any computer.

**Against:**
- If the shell crashes, the open apps close. The wadspaces are meant to go on running and wait for it (`wadspace/`), not tried
- A window goes through GTK and then labwc, which may cost a frame. Not measured on the phone
- GTK's renderer on the Adreno 610 has to keep up. Not tried

If those turn out badly on the phone, `src/server` can move to a compositor of its own; the rest stays.

| File | What |
|---|---|
| `server/` | The apps' display: windows, drawing, touch and text fields |
| `phone.rs` | The spaces (Home and the open wadspaces) and the gestures |
| `switch.rs` | Cards, the bar on top and the whole menu |
| `desk.rs`, `drawer.rs`, `shade.rs` | Home, all wadspaces, quick settings |
| `keys.rs` | The keyboard |
| `store.rs`, `link.rs` | What wadd says, and asking it |

A window's wadspace is known by the socket it came through, made by wadd for that wadspace, not by what the app says.
