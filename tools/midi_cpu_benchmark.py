# /// script
# requires-python = ">=3.10,<3.14"
# dependencies = [
#   "mido==1.3.3",
#   "psutil==7.0.0",
#   "python-rtmidi==1.5.8",
# ]
# ///
"""Send a repeatable MIDI pattern and sample a process's CPU use."""

import argparse
import csv
import heapq
import math
import os
from pathlib import Path
import sys
import time


PATTERN = (60, 64, 67, 72, 67, 64, 62, 65, 69, 74)


def positive_float(value):
    number = float(value)
    if not math.isfinite(number) or number <= 0:
        raise argparse.ArgumentTypeError("must be a finite number greater than zero")
    return number


def nonnegative_float(value):
    number = float(value)
    if not math.isfinite(number) or number < 0:
        raise argparse.ArgumentTypeError("must be a finite non-negative number")
    return number


def bounded_int(low, high):
    def parse(value):
        number = int(value)
        if not low <= number <= high:
            raise argparse.ArgumentTypeError(f"must be between {low} and {high}")
        return number

    return parse


def parser():
    result = argparse.ArgumentParser(description=__doc__)
    result.add_argument("--list-ports", action="store_true", help="list MIDI output ports and exit")
    result.add_argument("--port", help="exact MIDI output port name")
    result.add_argument("--pid", type=bounded_int(1, 2**31 - 1), help="process ID to measure")
    result.add_argument("--output", type=Path, help="new CSV file; existing files are not overwritten")
    result.add_argument("--duration", type=positive_float, default=30.0, help="playback duration in seconds (default: 30)")
    result.add_argument("--idle", type=nonnegative_float, default=10.0, help="idle baseline in seconds (default: 10)")
    result.add_argument("--cooldown", type=nonnegative_float, default=5.0, help="post-playback duration in seconds (default: 5)")
    result.add_argument("--rate", type=positive_float, default=10.0, help="note-ons per second (default: 10)")
    result.add_argument("--note-length", type=positive_float, default=0.08, help="note duration in seconds (default: 0.08)")
    result.add_argument("--sample-interval", type=positive_float, default=1.0, help="CPU sample interval in seconds (default: 1)")
    result.add_argument("--channel", type=bounded_int(1, 16), default=1, help="MIDI channel 1-16 (default: 1)")
    result.add_argument("--velocity", type=bounded_int(1, 127), default=80, help="note-on velocity (default: 80)")
    return result


def phase_at(elapsed, idle, duration):
    if elapsed < idle:
        return "idle"
    if elapsed < idle + duration:
        return "playing"
    return "cooldown"


def run_benchmark(args, process, port, message, writer, clock=time):
    start = clock.monotonic()
    play_start = start + args.idle
    play_end = play_start + args.duration
    end = play_end + args.cooldown
    last_sample = start
    last_cpu = sum(process.cpu_times()[:2])
    next_sample = start + args.sample_interval
    boundaries = [play_start, play_end, end]
    boundary_index = 0
    next_note_index = 0
    note_offs = []
    active_notes = {}
    sent = 0
    max_lateness = 0.0
    phase_totals = {}
    logical_cpus = os.cpu_count()
    if not logical_cpus:
        raise RuntimeError("could not determine the number of logical CPUs")

    def stop_note(note):
        port.send(message("note_off", channel=args.channel - 1, note=note, velocity=0))
        active_notes[note] -= 1
        if active_notes[note] == 0:
            del active_notes[note]

    try:
        while True:
            now = clock.monotonic()
            boundary_due = boundary_index < len(boundaries) and now >= boundaries[boundary_index]
            if now >= next_sample or boundary_due:
                cpu = sum(process.cpu_times()[:2])
                elapsed_sample = now - last_sample
                if elapsed_sample > 0:
                    phase = phase_at(last_sample - start, args.idle, args.duration)
                    cpu_seconds = cpu - last_cpu
                    writer.writerow(
                        (
                            f"{now - start:.6f}",
                            phase,
                            f"{elapsed_sample:.6f}",
                            f"{cpu_seconds / elapsed_sample * 100 / logical_cpus:.4f}",
                            sent,
                        )
                    )
                    total_wall, total_cpu = phase_totals.get(phase, (0.0, 0.0))
                    phase_totals[phase] = (total_wall + elapsed_sample, total_cpu + cpu_seconds)
                last_sample, last_cpu = now, cpu
                next_sample = now + args.sample_interval
                while boundary_index < len(boundaries) and boundaries[boundary_index] <= now:
                    boundary_index += 1

            while note_offs and note_offs[0][0] <= now:
                _, note = heapq.heappop(note_offs)
                stop_note(note)

            next_note = play_start + next_note_index / args.rate
            while next_note < play_end and next_note <= now and now < play_end:
                note = PATTERN[next_note_index % len(PATTERN)]
                port.send(message("note_on", channel=args.channel - 1, note=note, velocity=args.velocity))
                active_notes[note] = active_notes.get(note, 0) + 1
                heapq.heappush(note_offs, (clock.monotonic() + args.note_length, note))
                sent += 1
                max_lateness = max(max_lateness, now - next_note)
                next_note_index += 1
                next_note = play_start + next_note_index / args.rate
                now = clock.monotonic()

            if now >= end:
                break

            deadlines = [end, next_sample]
            if boundary_index < len(boundaries):
                deadlines.append(boundaries[boundary_index])
            if next_note < play_end and now < play_end:
                deadlines.append(next_note)
            if note_offs:
                deadlines.append(note_offs[0][0])
            clock.sleep(max(0.0, min(deadlines) - clock.monotonic()))
    finally:
        for note, count in list(active_notes.items()):
            for _ in range(count):
                stop_note(note)
    averages = {
        phase: cpu / wall * 100 / logical_cpus
        for phase, (wall, cpu) in phase_totals.items()
    }
    return sent, max_lateness, averages


def main(argv=None):
    import mido
    import psutil

    options = parser()
    args = options.parse_args(argv)
    if args.list_ports:
        names = mido.get_output_names()
        if not names:
            print("No MIDI output ports found.", file=sys.stderr)
            return 1
        for name in names:
            print(name)
        return 0
    if args.pid is None or args.port is None or args.output is None:
        options.error("--pid, --port and --output are required unless --list-ports is used")
    if args.note_length > len(PATTERN) / args.rate:
        options.error("--note-length must not overlap a repeated pitch in the pattern")
    if args.sample_interval > args.duration:
        options.error("--sample-interval must not exceed --duration")
    if args.rate > 100 or args.duration * args.rate > 100_000:
        options.error("rate must be at most 100 notes/s and playback at most 100,000 notes")

    try:
        process = psutil.Process(args.pid)
        print(f"Measuring PID {args.pid}: {process.name()}")
        with mido.open_output(args.port) as port:
            with args.output.open("x", newline="", encoding="utf-8") as file:
                writer = csv.writer(file)
                writer.writerow(("elapsed_seconds", "phase", "sample_seconds", "process_cpu_percent_total", "note_ons_sent"))
                print(f"Sending to {args.port}; recording to {args.output}")
                sent, max_lateness, averages = run_benchmark(args, process, port, mido.Message, writer)
        print(f"Sent {sent} notes; maximum note scheduling delay: {max_lateness * 1000:.1f} ms")
        print("CPU percentage is normalized across logical CPUs, like Windows Task Manager.")
        for phase, average in averages.items():
            print(f"{phase}: {average:.2f}% average process CPU")
        return 0
    except (OSError, RuntimeError, ValueError, psutil.Error) as error:
        print(f"Benchmark failed: {error}", file=sys.stderr)
        return 1
    except KeyboardInterrupt:
        print("\nBenchmark interrupted; active notes were released.", file=sys.stderr)
        return 130


if __name__ == "__main__":
    sys.exit(main())
