---
name: media
description: Regenerate the README and gallery images and loops for Deep Field scenes with Design/Brand/media.py. Use when a scene's look or behavior changes substantially (new elements, colors, models or default look), when a scene is added, or when asked to update the README media.
---

# Update the README media

Every image and loop in `README.md` and `docs/gallery.md` is rendered by the app through
`Design/Brand/media.py` (see `Design/Brand/README.md`). It needs Python 3 with numpy and Pillow,
and ffmpeg.

1. Update the scene's entries in `SCENES` in `Design/Brand/media.py`: pick a moment that shows the
   change well.
2. Rerun only the parts that show the scene (the script's options are in
   `Design/Brand/README.md`). `just media` reruns everything, including `brand.py`.
3. Look at every new image and loop before you commit. Compare it with the old one.
4. Commit the new media with the change that caused it, in the same PR.

Longer or higher quality videos go on a release as attachments, not in the repo.
