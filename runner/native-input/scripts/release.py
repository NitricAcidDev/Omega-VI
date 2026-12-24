#!/usr/bin/env python3
"""Publishes a tag's packages as a Forgejo release. Run by the workflow: release.py <tag> <file>...

The release is a draft until every file is up, so nobody sees half of one. A run again for the
same tag starts over when the last one left a draft, and stops when the release is already out.
From the environment: GITHUB_API_URL, GITHUB_REPOSITORY, TOKEN. The text is dist/release-notes.md.
"""

import json
import os
import sys
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

API = f"{os.environ['GITHUB_API_URL'].rstrip('/')}/repos/{os.environ['GITHUB_REPOSITORY']}/releases"


def call(method, path="", body=None, kind="application/json"):
    data = json.dumps(body).encode() if isinstance(body, dict) else body
    # git.gtahub.st answers 403 to urllib's own User-Agent.
    headers = {"Authorization": f"token {os.environ['TOKEN']}", "Content-Type": kind, "User-Agent": "jf-pc-native-controls"}
    try:
        with urllib.request.urlopen(urllib.request.Request(API + path, data, headers, method=method), timeout=300) as r:
            text = r.read()
    except urllib.error.HTTPError as e:
        sys.exit(f"{method} {API}{path}: HTTP {e.code} {e.reason}: {e.read()[:300].decode(errors='replace')}")
    return json.loads(text) if text else None


def upload(release, file):
    edge = "jf-pc-native-controls-upload-7f3a91"
    head = f'--{edge}\r\nContent-Disposition: form-data; name="attachment"; filename="{file.name}"\r\n'
    body = head.encode() + b"Content-Type: application/octet-stream\r\n\r\n" + file.read_bytes() + f"\r\n--{edge}--\r\n".encode()
    name = urllib.parse.quote(file.name)
    call("POST", f"/{release}/assets?name={name}", body, f"multipart/form-data; boundary={edge}")
    print("uploaded", file.name)


def main():
    tag, files = sys.argv[1], [Path(f) for f in sys.argv[2:]]
    missing = [str(f) for f in files if not f.is_file()]
    if not files or missing:
        sys.exit(f"nothing to upload: {missing}")
    for old in call("GET", "?limit=50"):
        if old["tag_name"] == tag:
            if not old["draft"]:
                sys.exit(f"{tag} is already released: {old['html_url']}")
            call("DELETE", f"/{old['id']}")
    made = call(
        "POST",
        body={
            "tag_name": tag,
            "name": f"JF PC Native Controls {tag}",
            "body": Path("dist/release-notes.md").read_text(encoding="utf-8"),
            "draft": True,
            "prerelease": "-" in tag,
        },
    )
    for file in files:
        upload(made["id"], file)
    print("released:", call("PATCH", f"/{made['id']}", {"draft": False})["html_url"])


main()
