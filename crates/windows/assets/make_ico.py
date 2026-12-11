"""Writes DeepField.ico, the Windows icon, from the Mac app icon (Design/Icons/AppIcon.png).

Both Windows programs embed it as icon resource 1 (see crates/windows/build.rs), which the taskbar, the
Customize window's corner and the tray read; the installer and Start menu entry use it too.
Rerun after changing AppIcon.png.
"""
import os
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
src = Image.open(os.path.join(HERE, "../../Design/Icons/AppIcon.png")).convert("RGBA")
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
src.save(os.path.join(HERE, "DeepField.ico"), sizes=[(s, s) for s in sizes])
