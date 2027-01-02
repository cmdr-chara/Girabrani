"""Regression tests for the Android frame reports."""

import unittest
from io import StringIO

from bench.frames import summarize, surfaceflinger, swipes, timings


class PresentationTests(unittest.TestCase):
    def test_rolling_window_straddles_two_blocks(self):
        # A stall spans the last interval of one block and the first of
        # the next. The pending fence resolves in the second dump.
        hz, rows = surfaceflinger(StringIO(
            "10000000\n0 0 0\n0 4000000 0\n0 14000000 0\n0 9223372036854775807 0\n"
            "10000000\n0 14000000 0\n0 24000000 0\n0 44000000 0\n"
            "0 64000000 0\n0 74000000 0\n"
        ))
        rows = list(rows)
        self.assertEqual(hz, 100)
        self.assertEqual(len(rows), 6)
        result = summarize(rows, hz, warmup=1, window=2)
        self.assertIn("worst 2 intervals 50.00 FPS at +0.01 s", result)
        self.assertIn("2/4 long intervals", result)
        self.assertNotIn("worst", summarize(rows, hz, warmup=1))
        with self.assertRaises(ValueError):
            summarize(rows, hz, warmup=1, window=5)

    def test_rejects_lost_history_and_rate_changes(self):
        for dump in ("10000000\n0 5000 0\n", "20000000\n0 2000 0\n"):
            with self.subTest(dump=dump), self.assertRaises(ValueError):
                surfaceflinger(StringIO("10000000\n0 2000 0\n" + dump))

    def test_swipes_skip_old_history_and_idle_but_include_the_first_interval(self):
        samples = StringIO(
            "start up 10\n0 1 0\n\n10000000\n0 1 0\n0 10000000 0\n"
            "0 20000000 0\n0 40000000 0\n16666667\n0 40000000 0\n"
            "start down 10\n0 40000000 0\n10000000\n0 40000000 0\n"
            "0 2010000000 0\n0 2020000000 0\n0 2040000000 0\n"
        )
        total, drag, coast = swipes(samples)
        self.assertIn("2 swipes: 66.67 FPS", total)
        self.assertIn("2/4 long intervals", total)
        self.assertIn("drag: 100.00 FPS", drag)
        self.assertIn("coast: 50.00 FPS", coast)

    def test_swipes_reject_truncated_starts_and_refresh_changes_while_moving(self):
        header = "start up 10\n0 1 0\n10000000\n"
        for sample in (
            "", "0 2 0\n0 3 0\n0 4 0\n", "0 1 0\n0 2 0\n16666667\n0 2 0\n0 3 0\n",
        ):
            with self.subTest(sample=sample), self.assertRaises(ValueError):
                list(swipes(StringIO(header + sample)))

    def test_stage_times_distinguish_zero_and_unavailable(self):
        data = StringIO(
            "seq,at_us,update_us,image_us,gpu_us\n"
            "0,100,99999,0,20\n1,110,2000,0,\n2,120,4000,0,60\n"
        )
        update, image, gpu = timings(data, warmup=1)
        self.assertIn("median 3.00 ms", update)
        self.assertIn("image (2/2) median 0.00 ms", image)
        self.assertIn("gpu (1/2) median 0.06 ms", gpu)
