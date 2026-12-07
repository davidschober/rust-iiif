#!/usr/bin/env python3
"""Generate synthetic sample images for the IIIF examples and tests.

    python3 -m venv .venv && .venv/bin/pip install numpy pillow tifffile imagecodecs
    .venv/bin/python scripts/make-sample-images.py ./images

Writes:
  sample-pyramid.tif   6000x4000 tiled (256px) JPEG-compressed pyramidal TIFF
  sample-deflate.tif   3000x2000 tiled (512px) deflate pyramidal TIFF
  sample-strips.tif    1200x800  striped, LZW, grayscale TIFF (no pyramid)
  sample.jpg           2400x1600 baseline JPEG
  sample.png           800x600   RGBA PNG with transparency
  sample.jp2           3000x2000 JPEG 2000 (5 resolution levels)

Every image has a labelled grid so tile placement is easy to check by eye.
If you have libvips, `vips tiffsave in.jpg out.tif --tile --pyramid
--compression jpeg --tile-width 256 --tile-height 256` produces the same layout
as sample-pyramid.tif from any photo.
"""

import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont


def pattern(w, h, step=250):
    y, x = np.mgrid[0:h, 0:w].astype(np.float32)
    r = 128 + 127 * np.sin(x / w * np.pi * 3)
    g = 128 + 127 * np.sin(y / h * np.pi * 2 + 1)
    b = 128 + 127 * np.cos((x + y) / (w + h) * np.pi * 4)
    img = Image.fromarray(np.dstack([r, g, b]).clip(0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img)
    try:
        font = ImageFont.load_default(size=max(14, step // 7))
    except TypeError:
        font = ImageFont.load_default()
    for gx in range(0, w, step):
        d.line([(gx, 0), (gx, h)], fill=(255, 255, 255), width=2)
    for gy in range(0, h, step):
        d.line([(0, gy), (w, gy)], fill=(255, 255, 255), width=2)
    for gy in range(0, h, step):
        for gx in range(0, w, step):
            d.text((gx + 8, gy + 6), f"{gx},{gy}", fill=(0, 0, 0), font=font)
    cx, cy = w // 2, h // 2
    for rad in range(min(w, h) // 10, min(w, h) // 2, min(w, h) // 10):
        d.ellipse([cx - rad, cy - rad, cx + rad, cy + rad], outline=(20, 20, 20), width=6)
    d.rectangle([0, 0, w - 1, h - 1], outline=(255, 0, 0), width=8)
    d.text((24, h - 60), f"{w}x{h}", fill=(255, 255, 255), font=font)
    return img


def pyramid(img, min_side=256):
    levels = [img]
    while max(levels[-1].size) > min_side:
        w, h = levels[-1].size
        levels.append(levels[-1].resize(((w + 1) // 2, (h + 1) // 2), Image.LANCZOS))
    return levels


def write_pyramid_tiff(path, img, tile, compression, photometric="rgb", **kw):
    import tifffile

    levels = pyramid(img)
    with tifffile.TiffWriter(path, bigtiff=False) as tw:
        for i, lvl in enumerate(levels):
            arr = np.asarray(lvl)
            tw.write(
                arr,
                tile=(tile, tile),
                compression=compression,
                photometric="minisblack" if arr.ndim == 2 else photometric,
                subfiletype=0 if i == 0 else 1,
                metadata=None,
                **kw,
            )


def main(out):
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)

    big = pattern(6000, 4000)
    write_pyramid_tiff(
        out / "sample-pyramid.tif", big, 256, "jpeg", photometric="rgb", compressionargs={"level": 85}
    )
    print("wrote", out / "sample-pyramid.tif")

    mid = pattern(3000, 2000)
    write_pyramid_tiff(out / "sample-deflate.tif", mid, 512, "zlib")
    print("wrote", out / "sample-deflate.tif")

    import tifffile

    gray = np.asarray(pattern(1200, 800, step=200).convert("L"))
    tifffile.imwrite(out / "sample-strips.tif", gray, compression="lzw", rowsperstrip=64, photometric="minisblack")
    print("wrote", out / "sample-strips.tif")

    pattern(2400, 1600).save(out / "sample.jpg", quality=90)
    print("wrote", out / "sample.jpg")

    png = pattern(800, 600, step=100).convert("RGBA")
    a = np.asarray(png).copy()
    yy, xx = np.mgrid[0:600, 0:800]
    a[..., 3] = np.where(((xx - 400) ** 2 + (yy - 300) ** 2) < 280**2, 255, 60)
    Image.fromarray(a, "RGBA").save(out / "sample.png")
    print("wrote", out / "sample.png")

    try:
        import imagecodecs

        data = imagecodecs.jpeg2k_encode(np.asarray(mid), level=40, codecformat="jp2", numthreads=4, reversible=False, resolutions=6)
        (out / "sample.jp2").write_bytes(data)
        print("wrote", out / "sample.jp2")
    except Exception as e:  # noqa: BLE001
        print("skipped sample.jp2:", e)


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "./images")
