"""Record a scripted redpeek session into assets/demo.gif.

Runs redpeek in a pseudo-terminal, replays the keystrokes in SCRIPT, emulates
the screen with pyte and draws every frame with Pillow. macOS only (Menlo font).

    make demo-gif     # needs the docker Redis seeded with `make seed-reset`

usage: record_demo.py OUT.gif BINARY [ARGS...]
"""
import fcntl, os, pty, select, signal, struct, sys, termios, time
import pyte
from PIL import Image, ImageDraw, ImageFont

COLS, ROWS = 104, 28
FONT = ImageFont.truetype("/System/Library/Fonts/Menlo.ttc", 15, index=0)
FONT_B = ImageFont.truetype("/System/Library/Fonts/Menlo.ttc", 15, index=1)
CW = round(FONT.getlength("M"))
CH = 20
PAD = 14
TITLEBAR = 30

BG = (24, 24, 30)
FG = (214, 218, 230)
PALETTE = {
    "black": (40, 42, 54), "red": (237, 72, 84), "green": (125, 207, 120),
    "brown": (241, 196, 95), "yellow": (241, 196, 95), "blue": (110, 160, 255),
    "magenta": (205, 128, 235), "cyan": (100, 210, 220), "white": (214, 218, 230),
    "brightblack": (108, 112, 134), "brightred": (255, 120, 120), "brightgreen": (160, 230, 150),
    "brightbrown": (255, 220, 130), "brightyellow": (255, 220, 130), "brightblue": (150, 190, 255),
    "brightmagenta": (230, 160, 250), "brightcyan": (150, 230, 240), "brightwhite": (255, 255, 255),
}


def color(name, default):
    if name == "default":
        return default
    if name in PALETTE:
        return PALETTE[name]
    if len(name) == 6:
        try:
            return tuple(int(name[i:i + 2], 16) for i in (0, 2, 4))
        except ValueError:
            pass
    return default


# (keys, hold_ms_after). "@x" are special keys; plain strings are typed char by char.
SCRIPT = [
    ("", 1600),
    ("@enter", 700),                                      # expand config
    ("j", 400), ("j", 1900),                              # feature-flags JSON
    ("/", 500), ("TYPE:user:1", 700), ("@enter", 400),
    ("j", 250), ("j", 250), ("j", 250), ("j", 1800),     # hash
    ("@esc", 600),
    ("/", 300), ("TYPE:events", 500), ("@enter", 300), ("j", 250), ("j", 2000),  # stream
    ("@esc", 500),
    ("1", 1200),                                          # shop db
    ("/", 300), ("TYPE:best", 500), ("@enter", 300), ("j", 250), ("j", 250), ("j", 2000),
    ("@esc", 400),
    (":", 500), ("TYPE:HGETALL shop:customer:7", 500), ("@enter", 2400),
    ("@esc", 600),
    ("?", 2600), ("@esc", 800),
]
KEYS = {"@enter": "\r", "@esc": "\x1b", "@tab": "\t", "@up": "\x1b[A", "@down": "\x1b[B"}

out, cmd = sys.argv[1], sys.argv[2:]
screen = pyte.Screen(COLS, ROWS)
stream = pyte.ByteStream(screen)
pid, fd = pty.fork()
if pid == 0:
    os.environ["TERM"] = "xterm-256color"
    os.execvp(cmd[0], cmd)
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))


def pump(secs):
    end = time.time() + secs
    while time.time() < end:
        r, _, _ = select.select([fd], [], [], 0.02)
        if r:
            try:
                data = os.read(fd, 65536)
            except OSError:
                return
            if b"\x1b[6n" in data:
                os.write(fd, b"\x1b[1;1R")
            stream.feed(data)


def snapshot():
    rows = []
    for y in range(ROWS):
        line = screen.buffer[y]
        rows.append([(line[x].data, line[x].fg, line[x].bg, line[x].bold, line[x].reverse) for x in range(COLS)])
    cur = None if screen.cursor.hidden else (screen.cursor.x, screen.cursor.y)
    return rows, cur


frames = []  # (snapshot, duration_ms)


def capture(ms):
    pump(0.15)
    frames.append((snapshot(), ms))


pump(1.5)
for keys, hold in SCRIPT:
    if keys.startswith("TYPE:"):
        for ch in keys[5:]:
            os.write(fd, ch.encode())
            capture(70)
        frames[-1] = (frames[-1][0], hold)
        continue
    if keys:
        os.write(fd, KEYS.get(keys, keys).encode())
    capture(hold)
os.write(fd, b"q")
pump(0.5)
try:
    os.kill(pid, signal.SIGKILL)
except ProcessLookupError:
    pass

W = PAD * 2 + COLS * CW
H = TITLEBAR + PAD * 2 + ROWS * CH


def render(snap):
    rows, cur = snap
    img = Image.new("RGB", (W, H), BG)
    d = ImageDraw.Draw(img)
    # window chrome
    d.rectangle([0, 0, W, TITLEBAR], fill=(36, 36, 44))
    for i, c in enumerate([(255, 95, 87), (254, 188, 46), (40, 200, 64)]):
        d.ellipse([14 + i * 22, 9, 26 + i * 22, 21], fill=c)
    d.text((W // 2 - 30, 7), "redpeek", font=FONT, fill=(150, 150, 165))
    oy = TITLEBAR + PAD
    for y, row in enumerate(rows):
        for x, (ch, fg, bg, bold, rev) in enumerate(row):
            f = color(fg, FG)
            b = color(bg, BG)
            if fg == "black" and bg != "default":
                f = (20, 20, 24)
            if rev:
                f, b = b, f
            px, py = PAD + x * CW, oy + y * CH
            if b != BG:
                d.rectangle([px, py, px + CW, py + CH], fill=b)
            if cur and (x, y) == cur:
                d.rectangle([px, py, px + CW, py + CH], fill=FG)
                f = BG
            if ch.strip():
                d.text((px, py + 2), ch, font=FONT_B if bold else FONT, fill=f)
    return img


images = [render(s) for s, _ in frames]
durations = [ms for _, ms in frames]
# dedupe identical consecutive frames
out_imgs, out_durs = [], []
for im, ms in zip(images, durations):
    if out_imgs and im.tobytes() == out_imgs[-1].tobytes():
        out_durs[-1] += ms
    else:
        out_imgs.append(im)
        out_durs.append(ms)
pal = [im.convert("P", palette=Image.ADAPTIVE, colors=64) for im in out_imgs]
pal[0].save(out, save_all=True, append_images=pal[1:], duration=out_durs, loop=0, optimize=True)
print(f"{len(pal)} frames, {sum(out_durs)/1000:.1f}s, {os.path.getsize(out)//1024} KB, {W}x{H}")
