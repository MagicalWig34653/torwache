#!/usr/bin/env python3
"""One honest visitor against a running container: challenge, proof of work, solve, siteverify.

Usage: accept.py HOST -- COMMAND...   COMMAND runs a program inside the service container.
"""

import hashlib
import json
import subprocess
import sys
import time
import urllib.parse

host, command = sys.argv[1], sys.argv[3:]
BASE = "http://127.0.0.1:8080"


def run(*args):
    return subprocess.run(command + list(args), check=True, capture_output=True, text=True).stdout


def post(path, data, form=False):
    body = data if form else json.dumps(data)
    kind = "application/x-www-form-urlencoded" if form else "application/json"
    return json.loads(run("wget", "-qO-", f"--header=Origin: https://{host}",
                          f"--header=Content-Type: {kind}", f"--post-data={body}", BASE + path))


task = post("/v1/challenge", {"sitekey": "sk_contact_0001", "action": "contact", "automation": False})
nonce = 0
while True:
    digest = hashlib.sha256(f"{task['challenge']}:{nonce}".encode()).digest()
    if int.from_bytes(digest[:4], "big") >> (32 - task["bits"]) == 0:
        break
    nonce += 1
time.sleep(task["min_age_ms"] / 1000 + 0.2)
token = post("/v1/solve", {"challenge": task["challenge"], "nonce": nonce})["token"]
secret = run("cat", "/run/secrets/contact_secret").strip()
result = post("/turnstile/v0/siteverify", urllib.parse.urlencode({"secret": secret, "response": token}), form=True)
if not result.get("success"):
    sys.exit(f"check rejected: {result}")
print(f"check accepted for {host}")
