#!/usr/bin/env python3
"""Drive a Vaachak X4 over USB and save screenshots, for documentation.

The X4 must be running Vaachak firmware with USB commands (it listens on
the USB-C serial port it already logs to). Needs pyserial; Pillow is
optional and turns the 1-bit BMPs into PNGs.

    pip install pyserial pillow

Examples:

    # one screenshot of whatever is on screen now
    tools/x4_screenshot.py shot home.png

    # press a button (right, left, ok, back, up, down, power)
    tools/x4_screenshot.py key down
    tools/x4_screenshot.py long back

    # save a screenshot on the X4's card instead (/VAACHAK/SHOTS)
    tools/x4_screenshot.py shot-sd

    # walk through screens from a script and save every shot
    tools/x4_screenshot.py run docs/screens.txt --out screenshots/raw

    # check the script (and list its shots) without a device
    tools/x4_screenshot.py run docs/screens.txt --dry-run

    # carry on from a shot after an interrupted run
    tools/x4_screenshot.py run docs/screens.txt --out screenshots/raw --from 12-calendar

    # check the USB link, or list candidate ports
    tools/x4_screenshot.py ping
    tools/x4_screenshot.py ports

A script has one command per line; blank lines and # comments are skipped:

    key ok
    key right 3          # press a button several times
    wait 1.5
    shot reader-library
    long back
    shot home

`shot NAME` waits --settle seconds first so the e-paper refresh is done.
A shot that arrives damaged is asked for again (--retries). After a run,
INDEX.md in the output folder lists every file saved, in tour order.
"""

import argparse
import base64
import glob
import os
import sys
import time

serial = None  # pyserial, imported when a device is needed (not for --dry-run)


def need_serial():
    global serial
    if serial is None:
        try:
            import serial as _serial  # pyserial
        except ImportError:
            sys.exit("pyserial is missing. On macOS, use a virtual environment: python3 -m venv ~/.venvs/x4 && source ~/.venvs/x4/bin/activate && pip install pyserial pillow")
        serial = _serial
    return serial

BUTTONS = ("right", "left", "ok", "back", "up", "down", "power")


def list_ports():
    pats = ["/dev/ttyACM*", "/dev/cu.usbmodem*", "/dev/tty.usbmodem*"]
    hits = [p for pat in pats for p in sorted(glob.glob(pat))]
    # macOS lists each device as cu.* and tty.*; only cu.* is wanted
    return [p for p in hits if not (p.startswith("/dev/tty.usbmodem") and "/dev/cu." + p[len("/dev/tty."):] in hits)]


def find_port():
    hits = list_ports()
    if hits:
        if len(hits) > 1:
            print("several ports found, using %s (others: %s); pick one with --port" % (hits[0], ", ".join(hits[1:])))
        return hits[0]
    if os.name == "nt":
        sys.exit("give the port with --port COM3 (see Device Manager)")
    sys.exit("no X4 found on USB; plug it in or give --port")


LEAVE_LINES = False  # --leave-lines: do not touch DTR/RTS when opening


def open_port(port):
    ser = need_serial().Serial()
    ser.port = port
    ser.baudrate = 115200
    ser.timeout = 0.2
    # the ESP32-C3 USB serial resets the chip on some DTR/RTS changes;
    # keep both released so opening the port leaves the X4 running
    if not LEAVE_LINES:
        ser.dtr = False
        ser.rts = False
    ser.open()
    time.sleep(0.2)
    ser.reset_input_buffer()
    return ser


def send(ser, line):
    ser.write((line.strip() + "\n").encode("ascii"))
    ser.flush()


def read_line(ser, deadline):
    buf = bytearray()
    while time.time() < deadline:
        ch = ser.read(1)
        if not ch:
            continue
        if ch == b"\n":
            return buf.decode("utf-8", "replace").rstrip("\r")
        buf += ch
    return None


def wait_for(ser, prefix, timeout):
    deadline = time.time() + timeout
    while True:
        line = read_line(ser, deadline)
        if line is None:
            raise TimeoutError("no '%s' reply from the X4" % prefix)
        # log lines may carry a level/colour prefix; look inside them too
        at = line.find(prefix)
        if at >= 0:
            return line[at:]


def ping(ser, wait=3):
    """True if the X4 answers the USB command channel."""
    send(ser, "help")
    try:
        wait_for(ser, "cmd:", wait)
        return True
    except TimeoutError:
        return False


def open_ready(port, boot=20):
    """Open the port and wait for the X4 to answer.

    Opening the port can reset the X4 (and on macOS the port vanishes and
    comes back while it restarts), so keep trying to reopen and ask again
    until it answers or `boot` seconds pass. Returns the open port, or None.
    """
    deadline = time.time() + boot
    ser = None
    while time.time() < deadline:
        try:
            if ser is None:
                ser = open_port(port)
            if ping(ser, 2):
                return ser
        except (OSError, need_serial().SerialException):
            if ser is not None:
                try:
                    ser.close()
                except Exception:
                    pass
                ser = None
            time.sleep(1)
    if ser is not None:
        ser.close()
    return None


def press(ser, verb, button):
    if button not in BUTTONS:
        sys.exit("unknown button '%s' (use one of %s)" % (button, ", ".join(BUTTONS)))
    send(ser, "%s %s" % (verb, button))
    reply = wait_for(ser, "cmd:", 5)
    if "error" in reply:
        raise RuntimeError(reply)


def shot_usb(ser, timeout=30):
    send(ser, "shot usb")
    head = wait_for(ser, "SHOT-BEGIN", 10).split()
    width, height, size = int(head[1]), int(head[2]), int(head[3])
    data = bytearray()
    deadline = time.time() + timeout
    while True:
        line = read_line(ser, deadline)
        if line is None:
            raise TimeoutError("screenshot stopped after %d of %d bytes" % (len(data), size))
        at = line.find("SHOT:")
        if at >= 0:
            data += base64.b64decode(line[at + 5:].strip())
            continue
        at = line.find("SHOT-END")
        if at >= 0:
            _, total, total_sum = line[at:].split()[:3]
            if int(total) != len(data) or (sum(data) & 0xFFFFFFFF) != int(total_sum):
                raise RuntimeError("screenshot arrived damaged; try again")
            if len(data) != size:
                raise RuntimeError("screenshot size %d, expected %d" % (len(data), size))
            return width, height, bytes(data)


def shot_retry(ser, retries):
    for attempt in range(retries + 1):
        try:
            return shot_usb(ser)
        except (RuntimeError, TimeoutError) as err:
            if attempt == retries:
                raise
            print("  %s; retrying (%d/%d)" % (err, attempt + 1, retries))
            time.sleep(1.0)
            ser.reset_input_buffer()


def save(bmp, path):
    root, ext = os.path.splitext(path)
    if not ext:
        ext = ".png"
        path = root + ext
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    if ext.lower() == ".bmp":
        with open(path, "wb") as f:
            f.write(bmp)
        return path
    try:
        from io import BytesIO

        from PIL import Image
    except ImportError:
        path = root + ".bmp"
        with open(path, "wb") as f:
            f.write(bmp)
        print("Pillow is missing, saved the BMP instead: pip install pillow")
        return path
    Image.open(BytesIO(bmp)).convert("L").save(path)
    return path


def parse_script(script):
    """Return [(line number, verb, arg, count)], failing on the first bad line."""
    steps = []
    with open(script, encoding="utf-8") as f:
        for num, raw in enumerate(f, 1):
            parts = raw.split("#", 1)[0].split()
            if not parts:
                continue
            verb = parts[0].lower()
            arg = parts[1] if len(parts) > 1 else ""
            where = "%s:%d" % (script, num)
            count = 1
            if verb in ("key", "long"):
                if arg.lower() not in BUTTONS:
                    sys.exit("%s: unknown button '%s' (use %s)" % (where, arg, ", ".join(BUTTONS)))
                if len(parts) > 2:
                    try:
                        count = int(parts[2])
                    except ValueError:
                        sys.exit("%s: repeat count must be a number" % where)
            elif verb == "wait":
                try:
                    float(arg or "1")
                except ValueError:
                    sys.exit("%s: wait needs seconds" % where)
            elif verb == "shot":
                if not arg:
                    sys.exit("%s: shot needs a file name" % where)
            elif verb != "shot-sd":
                sys.exit("%s: unknown command '%s'" % (where, verb))
            steps.append((num, verb, arg, count))
    return steps


def run_script(ser, script, out_dir, settle, gap=0.4, start=None, retries=2, dry=False):
    steps = parse_script(script)
    names = [a for _, v, a, _ in steps if v == "shot"]
    if start and start not in names:
        sys.exit("--from: no shot named '%s' in %s" % (start, script))
    if dry:
        for n in names:
            print(n)
        print("%d shots, %d steps: %s is valid" % (len(names), len(steps), script))
        return
    print("checking the X4 answers on USB...", flush=True)
    if not ping(ser, 5):
        sys.exit("the X4 does not answer USB commands; check the cable, close serial monitors and use Vaachak firmware 2.0.0 or newer")
    print("X4 ready, running %d steps (%d shots)" % (len(steps), len(names)), flush=True)
    saved = []
    skipping = bool(start)
    for idx, (num, verb, arg, count) in enumerate(steps, 1):
        print("[%d/%d] line %d: %s %s%s%s" % (idx, len(steps), num, verb, arg, " x%d" % count if count > 1 else "", " (replaying)" if skipping else ""), flush=True)
        if skipping and verb == "shot" and arg == start:
            skipping = False
        if verb in ("key", "long"):
            # while skipping toward --from, button presses are still sent
            # (without the shots) because opening the port restarts the X4
            # on Home, so the tour has to walk back to that screen
            for _ in range(count):
                press(ser, verb, arg.lower())
                if count > 1:
                    time.sleep(gap)
        elif verb == "wait":
            time.sleep(float(arg or "1"))
        elif skipping:
            continue
        elif verb == "shot":
            time.sleep(settle)
            width, height, bmp = shot_retry(ser, retries)
            path = save(bmp, os.path.join(out_dir, arg))
            saved.append((path, width, height))
            print("  saved %s (%dx%d)" % (path, width, height), flush=True)
        elif verb == "shot-sd" and not skipping:
            time.sleep(settle)
            send(ser, "shot")
            print(wait_for(ser, "cmd: shot", 15))
    if saved:
        write_index(out_dir, saved)


def write_index(out_dir, saved):
    path = os.path.join(out_dir, "INDEX.md")
    with open(path, "w", encoding="utf-8") as f:
        f.write("# Screenshots taken %s\n\n" % time.strftime("%Y-%m-%d %H:%M"))
        for p, w, h in saved:
            f.write("- %s (%dx%d)\n" % (os.path.basename(p), w, h))
    print("index", path)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--port", help="serial port (default: first USB modem found)")
    ap.add_argument("--settle", type=float, default=1.0, help="seconds to wait before each scripted shot")
    ap.add_argument("--out", default=".", help="folder for scripted shots")
    ap.add_argument("--dry-run", action="store_true", help="with run: check the script and list its shots, no device needed")
    ap.add_argument("--from", dest="start", metavar="SHOT", help="with run: skip everything before this shot name")
    ap.add_argument("--leave-lines", action="store_true", help="do not touch DTR/RTS when opening the port (try this if the X4 restarts every time the tool starts)")
    ap.add_argument("--retries", type=int, default=2, help="times to ask again for a damaged shot (default 2)")
    ap.add_argument("command", choices=["shot", "shot-sd", "key", "long", "run", "ping", "ports"])
    ap.add_argument("arg", nargs="?")
    args = ap.parse_args()

    global LEAVE_LINES
    LEAVE_LINES = args.leave_lines
    if args.command == "ports":
        ports = list_ports()
        print("\n".join(ports) if ports else "no USB serial ports found")
        return
    if args.command == "run" and args.dry_run:
        if not args.arg:
            sys.exit("give the script file")
        run_script(None, args.arg, args.out, args.settle, start=args.start, dry=True)
        return

    ser = open_ready(args.port or find_port())
    if ser is None:
        sys.exit("the X4 does not answer USB commands; check the cable, close serial monitors and use Vaachak firmware 2.0.0 or newer")
    try:
        if args.command == "ping":
            ok = ping(ser)
            print("X4 answers on USB" if ok else "no answer from the X4")
            sys.exit(0 if ok else 1)
        elif args.command == "shot":
            width, height, bmp = shot_retry(ser, args.retries)
            print("saved %s (%dx%d)" % (save(bmp, args.arg or "x4-screenshot.png"), width, height))
        elif args.command == "shot-sd":
            send(ser, "shot")
            print(wait_for(ser, "cmd: shot", 15))
        elif args.command in ("key", "long"):
            if not args.arg:
                sys.exit("say which button: " + ", ".join(BUTTONS))
            press(ser, args.command, args.arg.lower())
        elif args.command == "run":
            if not args.arg:
                sys.exit("give the script file")
            run_script(ser, args.arg, args.out, args.settle, start=args.start, retries=args.retries)
    finally:
        ser.close()


if __name__ == "__main__":
    main()
