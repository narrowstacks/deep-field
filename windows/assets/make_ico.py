"""Writes DeepField.ico, the Windows icon, from the Mac app icon (Design/Icons/AppIcon.png).

Both Windows programs embed it as icon resource 1 (see windows/build.rs), which the taskbar, the
Customize window's corner and the tray read; the installer and Start menu entry use it too.
Rerun after changing AppIcon.png.

The file is written by hand rather than by Pillow's ICO writer, which stores every size as PNG
and leaves each entry's plane count at 0. This writes the conventional layout, the most widely
compatible one: 32-bit BMP frames (with their AND mask) for the small sizes, PNG only for 256,
and one plane per entry. CI loads the embedded icon at 16 and 32 px to check (.github/workflows/windows.yml).
"""
import io
import os
import struct

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]


def bmp_frame(im):
    """A 32-bit DIB icon frame: the header (height doubled for the mask), BGRA rows bottom-up,
    then the 1-bit AND mask, set where the pixel is fully transparent."""
    w, h = im.size
    px = im.load()
    header = struct.pack("<IiiHHIIiiII", 40, w, h * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    color = bytearray()
    mask = bytearray()
    mask_row = (w + 31) // 32 * 4
    for y in reversed(range(h)):
        row = bytearray(mask_row)
        for x in range(w):
            r, g, b, a = px[x, y]
            color += bytes((b, g, r, a))
            if a == 0:
                row[x // 8] |= 0x80 >> (x % 8)
        mask += row
    return header + bytes(color) + bytes(mask)


def png_frame(im):
    out = io.BytesIO()
    im.save(out, "PNG", optimize=True)
    return out.getvalue()


def main():
    src = Image.open(os.path.join(HERE, "../../Design/Icons/AppIcon.png")).convert("RGBA")
    frames = []
    for s in SIZES:
        im = src.resize((s, s), Image.Resampling.LANCZOS)
        frames.append((s, png_frame(im) if s >= 256 else bmp_frame(im)))
    offset = 6 + 16 * len(frames)
    out = bytearray(struct.pack("<HHH", 0, 1, len(frames)))
    for s, data in frames:
        # a width or height of 256 is stored as 0
        out += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    for _, data in frames:
        out += data
    with open(os.path.join(HERE, "DeepField.ico"), "wb") as f:
        f.write(out)


if __name__ == "__main__":
    main()
