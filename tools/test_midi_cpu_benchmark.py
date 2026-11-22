import csv
import io
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import midi_cpu_benchmark as benchmark


class Clock:
    def __init__(self):
        self.now = 0.0

    def monotonic(self):
        return self.now

    def sleep(self, seconds):
        self.now += seconds


class Process:
    def __init__(self, clock):
        self.clock = clock

    def cpu_times(self):
        return (self.clock.now * 0.4, 0.0)


class Port:
    def __init__(self, clock):
        self.clock = clock
        self.messages = []

    def send(self, message):
        self.messages.append((self.clock.now, message))


def message(kind, **kwargs):
    return SimpleNamespace(type=kind, **kwargs)


class BenchmarkTests(unittest.TestCase):
    def setUp(self):
        self.args = SimpleNamespace(
            idle=1.0,
            duration=1.0,
            cooldown=1.0,
            rate=4.0,
            note_length=0.1,
            sample_interval=0.5,
            channel=1,
            velocity=80,
        )
        self.clock = Clock()
        self.port = Port(self.clock)
        self.output = io.StringIO()

    @patch.object(benchmark.os, "cpu_count", return_value=4)
    def test_schedule_and_cpu_samples_cover_all_phases(self, _):
        sent, lateness, averages = benchmark.run_benchmark(
            self.args,
            Process(self.clock),
            self.port,
            message,
            csv.writer(self.output),
            self.clock,
        )
        self.assertEqual(sent, 4)
        self.assertEqual(lateness, 0.0)
        self.assertEqual(averages.keys(), {"idle", "playing", "cooldown"})
        for average in averages.values():
            self.assertAlmostEqual(average, 10.0)
        ons = [(time, msg.note) for time, msg in self.port.messages if msg.type == "note_on"]
        offs = [(time, msg.note) for time, msg in self.port.messages if msg.type == "note_off"]
        self.assertEqual(ons, [(1.0, 60), (1.25, 64), (1.5, 67), (1.75, 72)])
        self.assertEqual([note for _, note in offs], [60, 64, 67, 72])
        for (on_time, _), (off_time, _) in zip(ons, offs):
            self.assertAlmostEqual(off_time - on_time, 0.1)
        rows = list(csv.reader(io.StringIO(self.output.getvalue())))
        self.assertEqual([row[1] for row in rows], ["idle", "idle", "playing", "playing", "cooldown", "cooldown"])
        self.assertTrue(all(abs(float(row[3]) - 10.0) < 0.001 for row in rows))

    def test_active_notes_are_released_when_sampling_fails(self):
        class FailingProcess(Process):
            def cpu_times(self):
                if self.clock.now >= 1.5:
                    raise RuntimeError("process exited")
                return super().cpu_times()

        self.args.note_length = 1.0
        with self.assertRaisesRegex(RuntimeError, "process exited"):
            benchmark.run_benchmark(
                self.args, FailingProcess(self.clock), self.port, message,
                csv.writer(self.output), self.clock,
            )
        ons = [msg.note for _, msg in self.port.messages if msg.type == "note_on"]
        offs = [msg.note for _, msg in self.port.messages if msg.type == "note_off"]
        self.assertEqual(ons, offs)

    def test_argument_validation(self):
        for value in ("nan", "inf", "0", "-1"):
            with self.assertRaises(benchmark.argparse.ArgumentTypeError):
                benchmark.positive_float(value)

    def test_cli_writes_csv_without_a_real_midi_device(self):
        messages = []

        class Output:
            def __enter__(self):
                return self

            def __exit__(self, *_):
                pass

            def send(self, item):
                messages.append(item)

        mido = SimpleNamespace(open_output=lambda _: Output(), Message=message)
        psutil = SimpleNamespace(
            Process=lambda _: SimpleNamespace(name=lambda: "standalone", cpu_times=lambda: (0, 0)),
            Error=type("PsutilError", (Exception,), {}),
        )
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "result.csv"
            args = [
                "--pid", "123", "--port", "test", "--output", str(path),
                "--idle", "0", "--duration", "0.05", "--cooldown", "0",
                "--sample-interval", "0.02", "--note-length", "0.01",
            ]
            with patch.dict("sys.modules", {"mido": mido, "psutil": psutil}):
                self.assertEqual(benchmark.main(args), 0)
                self.assertEqual(benchmark.main(args), 1)
            with path.open(newline="", encoding="utf-8") as file:
                rows = list(csv.DictReader(file))
            self.assertTrue(rows)
            self.assertTrue(all(row["phase"] == "playing" for row in rows))
            self.assertEqual([msg.type for msg in messages], ["note_on", "note_off"])


if __name__ == "__main__":
    unittest.main()
