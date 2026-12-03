"""Store the switch account for the practical exam and the automatic restore (2026-11-27).

The user creates the account on the switch first (privilege 15), e.g.:
    configure terminal
    username noras-exam privilege 15 secret <password>
    end
    write memory
then runs this script and types the same password (asked twice). It is written to
~/.config/noras-secrets/exam-device.json (mode 0600, folder 0700) - OUTSIDE Dropbox (the
project folder is synced to the cloud) and outside ~/.hermes. Only the hermes-tools container
mounts that folder; Hermes itself (~/.hermes) cannot read it and never sees the
password: it only gets a short-lived exam token for the guarded device tool.

Usage (from the NORAS directory):
  python3 server-ubuntu-1/hermes-tools/set_exam_account.py
"""
import getpass
import json
import os
import sys

DIR = os.path.expanduser("~/.config/noras-secrets")
PATH = os.path.join(DIR, "exam-device.json")
user = input("Switch exam account [noras-exam]: ").strip() or "noras-exam"
pw = getpass.getpass("Its password (as set on the switch): ")
if not pw or getpass.getpass("Again: ") != pw:
    sys.exit("Passwords empty or different; nothing saved")
os.makedirs(DIR, mode=0o700, exist_ok=True)
os.chmod(DIR, 0o700)
fd = os.open(PATH, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
with os.fdopen(fd, "w") as f:
    json.dump({"username": user, "password": pw}, f)
print(f"Saved for user {user} in {os.path.normpath(PATH)} (0600). Hermes cannot read it.")
