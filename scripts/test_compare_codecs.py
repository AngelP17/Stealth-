"""Regression tests for the timed search, without relying on encoder speed."""
import subprocess
import unittest
from unittest.mock import Mock, patch

import compare_codecs as compare


class BudgetSearchTests(unittest.TestCase):
    def test_counts_every_attempt_until_first_fit(self):
        dest = Mock()
        dest.is_file.return_value = True
        dest.stat.side_effect = [Mock(st_size=21), Mock(st_size=20)]
        command = Mock(side_effect=[["q95"], ["q87"]])
        success = subprocess.CompletedProcess([], 0, b"", b"")
        with patch.object(compare, "gnu_run", side_effect=[
            (success, 1.0, 2048), (success, 1.0, 1024),
        ]) as launch, patch.object(compare.time, "perf_counter", side_effect=[0, 0.015]):
            result = compare.budget_search([95, 87, 79], command, {}, dest, 20)
        self.assertEqual(result, (87, 15.0, 2048, 2))
        self.assertEqual(launch.call_count, 2)
        dest.unlink.assert_called_once()

    def test_unreachable_still_times_the_whole_grid(self):
        dest = Mock()
        dest.is_file.return_value = True
        dest.stat.return_value.st_size = 21
        success = subprocess.CompletedProcess([], 0, b"", b"")
        with patch.object(compare, "gnu_run", return_value=(success, 2.0, 3072)) as launch, \
             patch.object(compare.time, "perf_counter", side_effect=[0, 0.025]):
            result = compare.budget_search([95, 87], lambda *_: [], {}, dest, 20)
        self.assertEqual(result, (None, 25.0, 3072, 2))
        self.assertEqual(launch.call_count, 2)
        self.assertEqual(dest.unlink.call_count, 2)


if __name__ == "__main__":
    unittest.main()
