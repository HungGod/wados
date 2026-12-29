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
| `lock.rs` | The lock screen: PIN or password, checked by PAM (`wados-lock`) |
| `sheets.rs` | What comes up from the bottom: a name, focus, wallpaper, access, power |
| `notes.rs` | Notifications (`org.freedesktop.Notifications`) |
| `system.rs` | Battery, brightness, flashlight, volume, the panel, restart and off |
| `keys.rs` | The keyboard |
| `bus.rs` | `io.wados.Shell`: the Builder asks it to open a wadspace or start a focus |
| `store.rs`, `link.rs` | What wadd says, and asking it |

A window's wadspace is known by the socket it came through, made by wadd for that wadspace, not by what the app says.

The Builder is a program of its own, `apps/wados-builder`; it talks to wadd like Settings does.

## How it behaves

- **Lock:** it starts locked. After 5 wrong tries it waits 30 s, then 1, 5 and 15 min; a restart doesn't clear that. The locked screen goes off after 15 s
- **Power button:** pressed, the screen goes off and locks, or comes on; held, a menu
- **Focus:** wadd keeps the time. Until it's over, only that wadspace opens, and the phone's own apps don't

## What it doesn't do yet

- **Access only shows** what a wadspace can use. wadd has no switches for one wadspace's internet, microphone or camera
- Notifications from programs inside a wadspace don't reach the phone
- "Starts with" isn't in the Builder
- Phone, Messages and Camera, media controls, battery saver

## Trying it on a computer

`mobile/scripts/try.sh` sets these; the phone sets only `WADOS_PHONE`.

| Variable | What |
|---|---|
| `WADOS_PHONE=1` | The phone's sizes and defaults, in every WadOS program |
| `WADOS_SYS` | Another `/sys/class`: a pretend battery, light and lamp |
| `WADOS_LOGIND_DRY_RUN=1` | Restart and Turn off only say so |
| `WADOS_NO_LOCK=1` | Starts unlocked |
| `WADOS_TEST_PIN` | A PIN instead of PAM's (debug builds only) |
