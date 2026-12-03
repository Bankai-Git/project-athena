"""Restore a device config from an Oxidized version, like Windows System Restore (2026-11-27).

Oxidized keeps every backup of every device as a Git version. This script lists them, shows what
changed, and hands one version to the switch over HTTP on the management network. The switch
itself does the restore (`configure replace`), started by the administrator, who types the
admin password in the CLI as usual: NORAS never stores or uses a privileged device account.

  list  [node]              versions, newest first
  diff  <version> [node]    what changed from that version to the newest backup
  serve <version> [node]    serve that version once to the switch, then print the CLI steps

Transport: HTTP over TCP (UDP/TFTP is against the transport policy). The file is served only on
192.168.100.1:8099, under a random one-time path, only to the management network, and for at
most 10 minutes. The host firewall needs, once (user runs it):
  sudo ufw allow in on eno49 from 192.168.100.0/24 to 192.168.100.1 port 8099 proto tcp

Usage (from the NORAS directory):
  python3 noras-core/noras-monitoring/oxidized/restore_config.py list
"""
import argparse
import http.server
import ipaddress
import secrets
import subprocess
import sys
import threading

REPO = "/home/oxidized/.config/oxidized/data/configs.git"
BIND, PORT, MGMT = "192.168.100.1", 8099, ipaddress.ip_network("192.168.100.0/24")
DEFAULT_NODE = "sw-2960s-01"


def oxidized_container() -> str:
    out = subprocess.run(["docker", "ps", "--format", "{{.Names}}"], capture_output=True, text=True,
                         check=True).stdout.split()
    names = [n for n in out if "oxidized" in n]
    if not names:
        sys.exit("Oxidized container is not running")
    return names[0]


def git(*args: str) -> str:
    return subprocess.run(["docker", "exec", "-e", "TZ=Asia/Bangkok", "-u", "oxidized", oxidized_container(),
                           "git", "-C", REPO,
                           *args], capture_output=True, text=True, check=True).stdout


def clean(text: str) -> str:
    """The config itself: drop Oxidized's '!' header (show version/inventory), end at 'end'."""
    lines = text.splitlines()
    start = next((i for i, l in enumerate(lines) if l.strip() and not l.startswith("!")), 0)
    end = max((i for i, l in enumerate(lines) if l.strip() == "end"), default=len(lines) - 1)
    return "\n".join(lines[start:end + 1]) + "\n"


def versions(node: str) -> list[tuple[str, str, str]]:
    out = git("log", "--date=format-local:%Y-%m-%d %H:%M:%S", "--format=%h|%cd|%s", "--", node)
    return [tuple(l.split("|", 2)) for l in out.splitlines() if l]


def serve(node: str, version: str, minutes: int) -> None:
    body = clean(git("show", f"{version}:{node}")).encode()
    path = f"/{secrets.token_urlsafe(16)}/{node}.cfg"
    done = threading.Event()

    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            if ipaddress.ip_address(self.client_address[0]) not in MGMT or self.path != path:
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Type", "text/plain")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            print(f"  -> sent to {self.client_address[0]} ({len(body)} bytes)")
            done.set()

        def log_message(self, *a):
            pass

    httpd = http.server.HTTPServer((BIND, PORT), Handler)
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    url = f"http://{BIND}:{PORT}{path}"
    print(f"""
Serving {node} version {version} ({len(body)} bytes) for {minutes} min, once.

In the switch CLI (logged in as admin; the 2960S supports all of this, checked 2026-11-27), type:

  configure replace {url} list time 5
     -> answer Y; the switch fetches the file, shows each line it changes and starts a
        5-minute safety timer (needs "archive", set on 2026-11-27: path flash:noras-arch)
  then check that everything works (and that you can still reach the switch), and:
     configure confirm
     write memory
  If you lose access, do nothing: after 5 minutes the switch rolls back by itself.

Everyday edits get the same safety net:  configure terminal revert timer 5  ...  configure confirm
""")
    done.wait(minutes * 60)
    httpd.shutdown()
    print("Served; stopped." if done.is_set() else "Not requested in time; stopped.")


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("action", choices=["list", "diff", "serve"])
    ap.add_argument("args", nargs="*")
    ap.add_argument("--minutes", type=int, default=10)
    a = ap.parse_args()
    if a.action == "list":
        node = a.args[0] if a.args else DEFAULT_NODE
        for h, when, msg in versions(node):
            print(f"{h}  {when}  {msg}")
        return
    if not a.args:
        sys.exit(f"{a.action} needs a version (see: list)")
    version, node = a.args[0], (a.args[1] if len(a.args) > 1 else DEFAULT_NODE)
    if a.action == "diff":
        print(git("diff", version, "HEAD", "--", node) or "No difference from the newest backup.")
    else:
        serve(node, version, a.minutes)


if __name__ == "__main__":
    main()
