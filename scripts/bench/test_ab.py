#!/usr/bin/env python3
"""Checks ab.py's statistics and PNG reading without a GPU: python3 -m unittest scripts/bench/test_ab.py"""
import pathlib
import struct
import sys
import tempfile
import unittest
import zlib

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import ab  # noqa: E402


def png(path, w, h, rows, filters):
    """An 8-bit RGBA PNG whose row y is stored with filter type filters[y] (rows already filtered)."""
    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))
    raw = b"".join(bytes([f]) + r for f, r in zip(filters, rows))
    data = (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))
    pathlib.Path(path).write_bytes(data)


class Stats(unittest.TestCase):
    def test_quantile(self):
        self.assertEqual(ab.median([3, 1, 2]), 2)
        self.assertEqual(ab.median([1, 2, 3, 4]), 2.5)
        self.assertAlmostEqual(ab.quantile([0, 10], 0.25), 2.5)

    def test_median_ci_needs_six(self):
        self.assertIsNone(ab.median_ci([1, 2, 3, 4, 5]))
        lo, hi, cover = ab.median_ci(list(range(6)))
        self.assertEqual((lo, hi), (0, 5))
        self.assertGreaterEqual(cover, 0.95)

    def test_median_ci_ten(self):
        lo, hi, cover = ab.median_ci(list(range(10)))
        self.assertEqual((lo, hi), (1, 8))
        self.assertAlmostEqual(cover, 1 - 2 * 11 / 1024)

    def test_four_one_sided_rounds_are_not_a_result(self):
        # what fooled a bootstrap: four A/A rounds that all came out slower
        r = ab.compare([3.54, 3.51, 3.44, 3.56], [3.65, 3.96, 3.73, 3.91], 1.0)
        self.assertEqual(r["verdict"], "too few rounds")

    def test_noise_is_same(self):
        a = [10.0, 10.4, 9.8, 12.5, 10.1, 10.2, 13.0, 9.9, 10.0, 10.3]
        wobble = [0.98, 1.02, 1.01, 0.99, 1.03, 0.97, 1.0, 1.02, 0.98, 1.01]
        r = ab.compare(a, [x * k for x, k in zip(a, wobble)], 1.0)
        self.assertEqual(r["verdict"], "same")

    def test_drift_does_not_fool_pairs(self):
        # A slow GPU for half the test (the Eclipse report's 2 to 3 ms), B 2% slower throughout
        a = [10.5, 10.6, 13.2, 13.4, 13.1, 10.5, 10.6, 10.5, 13.3, 10.6]
        r = ab.compare(a, [x * 1.02 for x in a], 1.0)
        self.assertEqual(r["verdict"], "slower")
        self.assertAlmostEqual(r["change_pct"], 2.0, places=6)
        self.assertGreater(r["a_drift_pct"], 10)

    def test_small_but_real(self):
        a = [10.0] * 10
        r = ab.compare(a, [x * k for x, k in zip(a, [0.996, 0.993, 0.995, 0.99, 0.994, 0.995, 0.992, 0.996, 0.994, 0.995])], 1.0)
        self.assertEqual(r["verdict"], "likely faster")


class Pixels(unittest.TestCase):
    def test_filters_decode(self):
        with tempfile.TemporaryDirectory() as d:
            w, h = 3, 5
            plain = [bytes((x * 40 + y * 7 + c) & 255 for x in range(w) for c in range(4)) for y in range(h)]
            png(f"{d}/a.png", w, h, plain, [0] * h)
            # the same image with Sub on row 1 and Up on row 2
            sub = bytes((plain[1][i] - (plain[1][i - 4] if i >= 4 else 0)) & 255 for i in range(w * 4))
            up = bytes((plain[2][i] - plain[1][i]) & 255 for i in range(w * 4))
            png(f"{d}/b.png", w, h, [plain[0], sub, up, plain[3], plain[4]], [0, 1, 2, 0, 0])
            self.assertEqual(ab.png_pixels(f"{d}/a.png")[3], b"".join(plain))
            self.assertEqual(ab.png_pixels(f"{d}/b.png")[3], b"".join(plain))
            self.assertIsNone(ab.pixel_diff(f"{d}/a.png", f"{d}/b.png"))
            changed = [bytearray(r) for r in plain]
            changed[4][0] ^= 9
            png(f"{d}/c.png", w, h, [bytes(r) for r in changed], [0] * h)
            self.assertIn("1 of 15 pixels differ", ab.pixel_diff(f"{d}/a.png", f"{d}/c.png"))


class Args(unittest.TestCase):
    def test_vary(self):
        self.assertEqual(ab.parse_vary(["eclipseWorld=rock,ice", "pixelSize=1,4", "bloom=true"]),
                         [("eclipseWorld", ["rock", "ice"]), ("pixelSize", [1, 4]), ("bloom", [True])])
        self.assertEqual(ab.parse_vary(["none"]), [])


if __name__ == "__main__":
    unittest.main()
