#!/usr/bin/env python3
"""Releases the version in apps/native-mod/Cargo.toml from this PC: test, build, pack, tag, push
and publish. For a server with no Actions.

usage: python scripts/publish.py [--dry-run | --forget-token]

The token is read from GTAHUB_TOKEN, else from Windows Credential Manager, else asked for; one that
was asked for and works is kept there for the next release. It needs write access to the repository.
A tag that already exists is built as it is; otherwise HEAD of a clean main is tagged.
The build runs in C:\\jfbuild (JF_BUILD_DIR), so that the DLL carries no path with the user's
name. The folder is kept: it makes the next build faster.
"""

import argparse
import ctypes
import getpass
import hashlib
import json
import os
import re
import subprocess
import sys
import urllib.error
import urllib.request
import zipfile
from ctypes import wintypes
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BUILD = Path(os.environ.get("JF_BUILD_DIR", r"C:\jfbuild"))
NAME = "jf-pc-native-controls"


def run(*command, cwd=ROOT, env=None):
    print(">", *command)
    if subprocess.call([str(c) for c in command], cwd=cwd, env=env):
        sys.exit(f"failed: {' '.join(str(c) for c in command)}")


def git(*args, cwd=ROOT):
    return subprocess.check_output(["git", *args], cwd=cwd, text=True).strip()


def version_at(ref):
    text = git("show", f"{ref}:apps/native-mod/Cargo.toml")
    return re.search(r'^version = "(.*)"', text, re.M)[1]


def server():
    """(API address, owner/name) of origin."""
    found = re.match(r"https://(?:[^@/]+@)?([^/]+)/(.+?)(?:\.git)?/?$", git("remote", "get-url", "origin"))
    if not found:
        sys.exit("origin is not an https address")
    return f"https://{found[1]}/api/v1", found[2]


def released(api, repo, tag):
    request = urllib.request.Request(f"{api}/repos/{repo}/releases?limit=50", headers={"User-Agent": NAME})
    with urllib.request.urlopen(request, timeout=60) as reply:
        return next((r["html_url"] for r in json.load(reply) if r["tag_name"] == tag and not r["draft"]), None)


class Credential(ctypes.Structure):
    """CREDENTIALW."""

    _fields_ = [
        ("Flags", wintypes.DWORD),
        ("Type", wintypes.DWORD),
        ("TargetName", wintypes.LPWSTR),
        ("Comment", wintypes.LPWSTR),
        ("LastWritten", wintypes.FILETIME),
        ("CredentialBlobSize", wintypes.DWORD),
        ("CredentialBlob", ctypes.POINTER(ctypes.c_char)),
        ("Persist", wintypes.DWORD),
        ("AttributeCount", wintypes.DWORD),
        ("Attributes", ctypes.c_void_p),
        ("TargetAlias", wintypes.LPWSTR),
        ("UserName", wintypes.LPWSTR),
    ]


GENERIC, LOCAL_MACHINE = 1, 2  # CRED_TYPE_GENERIC; CRED_PERSIST_LOCAL_MACHINE: this user, this PC


def saved_token(target):
    """The token kept in Windows Credential Manager, or None."""
    api = ctypes.WinDLL("advapi32")
    api.CredFree.argtypes = [ctypes.c_void_p]
    found = ctypes.POINTER(Credential)()
    if not api.CredReadW(ctypes.c_wchar_p(target), GENERIC, 0, ctypes.byref(found)):
        return None
    try:
        return ctypes.string_at(found.contents.CredentialBlob, found.contents.CredentialBlobSize).decode()
    finally:
        api.CredFree(found)


def save_token(target, token):
    blob = token.encode()
    kept = Credential(Type=GENERIC, TargetName=target, UserName=NAME, Persist=LOCAL_MACHINE)
    kept.CredentialBlobSize = len(blob)
    kept.CredentialBlob = ctypes.cast(ctypes.create_string_buffer(blob), ctypes.POINTER(ctypes.c_char))
    return bool(ctypes.WinDLL("advapi32").CredWriteW(ctypes.byref(kept), 0))


def forget_token(target):
    return bool(ctypes.WinDLL("advapi32").CredDeleteW(ctypes.c_wchar_p(target), GENERIC, 0))


def get_token(api, repo, target):
    """A token that may push: the environment's, the one kept, or one asked for, which is then kept."""
    token = os.environ.get("GTAHUB_TOKEN")
    if token:
        token = token.strip()
        check_token(api, repo, token)
        return token
    token = saved_token(target)
    if token:
        if check_token(api, repo, token, kept=True):
            print("using the token kept in Windows Credential Manager")
            return token
        forget_token(target)
        print("the kept token no longer works; it was removed")
    token = getpass.getpass("Access token: ").strip().strip("\"'")
    if not re.fullmatch(r"[0-9A-Za-z_-]{20,}", token):
        sys.exit(f"that is not a token ({len(token)} characters; it should be one word of letters and digits)")
    check_token(api, repo, token)
    if save_token(target, token):
        print("the token is kept in Windows Credential Manager for the next release")
    else:
        print("note: the token could not be kept; the next release asks again")
    return token


def check_token(api, repo, token, kept=False):
    """Stops before the long build when the token is not one that may push. A `kept` one that the
    server refuses gives False instead."""
    headers = {"Authorization": f"token {token}", "User-Agent": NAME}
    try:
        with urllib.request.urlopen(urllib.request.Request(f"{api}/repos/{repo}", headers=headers), timeout=60) as reply:
            allowed = json.load(reply)["permissions"]["push"]
    except urllib.error.HTTPError as e:
        if kept and e.code == 401:
            return False
        sys.exit(f"the server answered HTTP {e.code} to the token: {e.read()[:300].decode(errors='replace')}")
    if not allowed:
        if kept:
            return False
        sys.exit("the token cannot write to the repository: give it 'repository: read and write'")
    return True


def carries_user_name(package):
    name = Path.home().name.lower()
    wanted = (name.encode(), name.encode("utf-16le"))
    with zipfile.ZipFile(package) as packed:
        return [n for n in packed.namelist() if any(w in packed.read(n).lower() for w in wanted)]


def main():
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    args.add_argument("--dry-run", action="store_true", help="test, build and pack; no tag, push or release")
    args.add_argument("--forget-token", action="store_true", help="remove the kept token, and stop")
    args = args.parse_args()
    dry = args.dry_run

    api, repo = server()
    target = f"{NAME} release token ({api})"
    if args.forget_token:
        print("the kept token was removed" if forget_token(target) else "no token is kept")
        return

    version = version_at("HEAD")
    tag = f"v{version}"
    tagged = bool(git("tag", "--list", tag))
    if not tagged:
        if git("branch", "--show-current") != "main":
            sys.exit(f"{tag} is new: release from main")
        if git("status", "--porcelain", "--untracked-files=no"):
            print("note: uncommitted changes stay out of it; the release is built from the last commit")
        if f"## {version}" not in git("show", "HEAD:CHANGELOG.md").splitlines():
            sys.exit(f"CHANGELOG.md has no '## {version}'")
    elif version_at(tag) != version:
        sys.exit(f"the tag {tag} holds another version")
    ref = tag if tagged else "HEAD"
    commit = git("rev-parse", f"{ref}^{{commit}}")

    already = released(api, repo, tag)
    if already and not dry:
        sys.exit(f"{tag} is already released: {already}")
    token = None
    if not dry:
        token = get_token(api, repo, target)

    source = BUILD / "src"
    for folder in ("tmp", "cargo", "target"):
        (BUILD / folder).mkdir(parents=True, exist_ok=True)
    if not source.exists():
        run("git", "clone", "--quiet", "--no-checkout", ROOT, source)
    run("git", "fetch", "--quiet", "--force", "--tags", ROOT, "HEAD", cwd=source)
    run("git", "checkout", "--quiet", "--force", "--detach", commit, cwd=source)

    env = dict(os.environ)
    env.pop("GTAHUB_TOKEN", None)  # no build script needs it
    env.update(
        CARGO_HOME=str(BUILD / "cargo"),
        CARGO_TARGET_DIR=str(BUILD / "target"),
        TEMP=str(BUILD / "tmp"),
        TMP=str(BUILD / "tmp"),
    )
    run("cargo", "test", "--locked", "--lib", "-p", "native-mod", "-p", "larp-hle", cwd=source, env=env)
    run("cargo", "build", "--locked", "--release", "-p", "native-mod", cwd=source, env=env)
    run(sys.executable, "scripts/package.py", "--target-dir", BUILD / "target" / "release", cwd=source, env=env)

    package = source / "dist" / f"{NAME}-{version}.zip"
    leaks = carries_user_name(package)
    if leaks:
        sys.exit(f"your user name is in {leaks}: not published")
    # The symbols zip stays here: a PDB holds the toolchain's paths, which are under the user's folder.
    sums = source / "dist" / "SHA256SUMS.txt"
    sums.write_bytes(f"{hashlib.sha256(package.read_bytes()).hexdigest()}  {package.name}\n".encode())

    if dry:
        print(f"dry run: {tag} at {commit[:8]} is ready in {package.parent}")
        return
    if not tagged:
        run("git", "tag", tag, commit)
        run("git", "push", "origin", "main", tag)
    else:
        run("git", "push", "origin", tag)
    env.update(TOKEN=token, GITHUB_API_URL=api, GITHUB_REPOSITORY=repo)
    run(sys.executable, ROOT / "scripts" / "release.py", tag, package, sums, cwd=source, env=env)


if __name__ == "__main__":
    main()
