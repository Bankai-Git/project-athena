#!/usr/bin/env python3
"""N.O.R.A.S. (2026-11-30): send IOS commands to the switch console (/dev/ttyUSB0, 9600 8N1) one
line at a time, waiting for the prompt after each, and print what the switch answers.

    python3 -I host/console/switch-console.py FILE        # lines of FILE ('!' lines skipped)
    python3 -I host/console/switch-console.py -c "show ip interface brief"

Secrets are never sent by this script: it stops when the switch asks for a password, so the
administrator types those lines in their own console (plink -serial /dev/ttyUSB0 ...).
Close every other program on the console first (plink/putty), or they take part of the answers.
"""
import re
import sys
import time

import serial  # pyserial

PORT = "/dev/ttyUSB0"
PROMPT = re.compile(rb"(?m)^[\w.-]+(\([\w-]+\))?[#>] ?$")
ASKS = re.compile(rb"(Username|Password|password): ?$")
DIALOG = re.compile(rb"\[yes/no\]: ?$")
CONFIRM = re.compile(rb"\[confirm\] ?$|\[OK\]|Destination filename \[[^\]]*\]\? ?$")


def read_until(s, timeout):
    buf = b""
    end = time.time() + timeout
    while time.time() < end:
        chunk = s.read(512)
        if chunk:
            buf += chunk
            if b"--More--" in buf[-20:]:
                s.write(b" ")
                continue
            tail = buf.rstrip(b"\r\n")[-120:].split(b"\n")[-1].strip(b"\r")
            if PROMPT.search(tail) or ASKS.search(tail) or DIALOG.search(tail):
                return buf, tail
            if CONFIRM.search(tail) and b"[OK]" not in tail:
                s.write(b"\r")
        else:
            time.sleep(0.05)
    return buf, b""


def out(b):
    sys.stdout.write(b.decode("ascii", "replace").replace("\r", ""))
    sys.stdout.flush()


def main():
    if len(sys.argv) >= 3 and sys.argv[1] == "-c":
        lines = sys.argv[2:]
    elif len(sys.argv) == 2:
        lines = open(sys.argv[1], encoding="ascii").read().splitlines()
    else:
        print(__doc__)
        return 2
    lines = [l.rstrip() for l in lines if l.strip() and not l.lstrip().startswith("!")]
    s = serial.Serial(PORT, 9600, bytesize=8, parity="N", stopbits=1, timeout=0.2)
    s.reset_input_buffer()
    s.write(b"\r")
    buf, tail = read_until(s, 8)
    if DIALOG.search(tail):  # factory-default "initial configuration dialog?"
        s.write(b"no\r")
        buf, tail = read_until(s, 30)
        s.write(b"\r")
        buf, tail = read_until(s, 8)
    out(buf)
    if ASKS.search(tail):
        print("\n[stop] the console asks for a login/password: type it yourself in plink, then run this again.")
        return 3
    if not tail:
        print("\n[stop] no prompt from the switch (is another program holding the console?).")
        return 4
    for line in lines:
        if tail.endswith(b">") and line not in ("enable",):
            s.write(b"enable\r")
            buf, tail = read_until(s, 8)
            out(buf)
            if ASKS.search(tail):
                print("\n[stop] enable asks for a password: type it yourself, then run this again.")
                return 3
        s.write(line.encode("ascii") + b"\r")
        buf, tail = read_until(s, 60 if line.startswith(("write", "copy", "crypto")) else 20)
        out(buf)
        if ASKS.search(tail):
            print(f"\n[stop] '{line}' asks for a password: type it yourself.")
            s.write(b"\x03")
            return 3
        if not tail:
            print(f"\n[stop] no prompt after '{line}'.")
            return 5
        if re.search(rb"% (Invalid|Incomplete|Ambiguous)", buf):
            print(f"\n[warn] the switch refused: {line}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
