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

A script has one command per line; blank lines and # comments are skipped:

    key ok
    key right 3          # press a button several times
    wait 1.5
    shot reader-library
    long back
    shot home

`shot NAME` waits --settle seconds first so the e-paper refresh is done.
"""

import argparse
import base64
import glob
import os
import sys
import time

try:
    import serial  # pyserial
except ImportError:  # pragma: no cover
    sys.exit("pyserial is missing: pip install pyserial")

BUTTONS = ("right", "left", "ok", "back", "up", "down", "power")


def find_port():
    pats = ["/dev/ttyACM*", "/dev/cu.usbmodem*", "/dev/tty.usbmodem*"]
    for pat in pats:
        hits = sorted(glob.glob(pat))
        if hits:
            return hits[0]
    if os.name == "nt":
        sys.exit("give the port with --port COM3 (see Device Manager)")
    sys.exit("no X4 found on USB; plug it in or give --port")


def open_port(port):
    ser = serial.Serial()
    ser.port = port
    ser.baudrate = 115200
    ser.timeout = 0.2
    # the ESP32-C3 USB serial resets the chip on some DTR/RTS changes;
    # keep both released so opening the port leaves the X4 running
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


def run_script(ser, script, out_dir, settle, gap=0.4):
    with open(script, encoding="utf-8") as f:
        lines = f.readlines()
    for num, raw in enumerate(lines, 1):
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        parts = line.split()
        verb = parts[0].lower()
        arg = parts[1] if len(parts) > 1 else ""
        if verb in ("key", "long"):
            count = int(parts[2]) if len(parts) > 2 else 1
            for _ in range(count):
                press(ser, verb, arg.lower())
                if count > 1:
                    time.sleep(gap)
        elif verb == "wait":
            time.sleep(float(arg or "1"))
        elif verb == "shot":
            if not arg:
                sys.exit("%s:%d: shot needs a file name" % (script, num))
            time.sleep(settle)
            _, _, bmp = shot_usb(ser)
            print("saved", save(bmp, os.path.join(out_dir, arg)))
        elif verb == "shot-sd":
            time.sleep(settle)
            send(ser, "shot")
            print(wait_for(ser, "cmd: shot", 15))
        else:
            sys.exit("%s:%d: unknown command '%s'" % (script, num, verb))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--port", help="serial port (default: first USB modem found)")
    ap.add_argument("--settle", type=float, default=1.0, help="seconds to wait before each scripted shot")
    ap.add_argument("--out", default=".", help="folder for scripted shots")
    ap.add_argument("command", choices=["shot", "shot-sd", "key", "long", "run"])
    ap.add_argument("arg", nargs="?")
    args = ap.parse_args()

    ser = open_port(args.port or find_port())
    try:
        if args.command == "shot":
            width, height, bmp = shot_usb(ser)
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
            run_script(ser, args.arg, args.out, args.settle)
    finally:
        ser.close()


if __name__ == "__main__":
    main()
