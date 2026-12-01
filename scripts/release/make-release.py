#!/usr/bin/env python3
"""Prepares a Sayzap release from the five installers.

    scripts/release/make-release.py --version 1.0.0-beta.1 --dir <artifacts> \
        --update-key <seed file> [--notes notes.md] [--publish] [--prerelease]

Writes into <artifacts>: SHA256SUMS.txt, update-manifest.json and update-manifest.json.sig
(signed with the update key via `sayzap-keygen sign-manifest`), and updates
site/src/data/release.json with each file's size and SHA-256. With --publish it creates the GitHub
release on nearbycoder/sayzap-site (pre-release unless --final) and uploads everything.
"""
import argparse, datetime, hashlib, json, os, subprocess, sys

REPO = "nearbycoder/sayzap-site"
ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
FILES = [
    # file, os, arch, kind, site label
    ("Sayzap-macOS-universal.dmg", "macos", "universal", "dmg", "macOS (Apple silicon & Intel)"),
    ("Sayzap-Windows-x64-Setup.exe", "windows", "x86_64", "nsis", "Windows installer"),
    ("Sayzap-Windows-x64-portable.zip", "windows", "x86_64", "zip", "Windows portable (.zip)"),
    ("Sayzap-Linux-x86_64.AppImage", "linux", "x86_64", "appimage", "AppImage"),
    ("Sayzap-Linux-amd64.deb", "linux", "x86_64", "deb", "Debian/Ubuntu (.deb)"),
]


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--version", required=True)
    ap.add_argument("--dir", required=True)
    ap.add_argument("--update-key", required=True, help="file with the update signing seed (keygen JSON or hex)")
    ap.add_argument("--notes", help="Markdown release notes")
    ap.add_argument("--publish", action="store_true")
    ap.add_argument("--final", action="store_true", help="a regular release instead of a pre-release")
    a = ap.parse_args()

    tag = "v" + a.version
    date = datetime.datetime.now(datetime.timezone.utc).date().isoformat()
    notes = open(a.notes).read().strip() if a.notes else f"Sayzap {a.version}"
    missing = [f for f, *_ in FILES if not os.path.exists(os.path.join(a.dir, f))]
    if missing:
        sys.exit(f"missing in {a.dir}: {', '.join(missing)}")

    assets, sums = [], []
    for name, os_, arch, kind, _ in FILES:
        p = os.path.join(a.dir, name)
        digest, size = sha256(p), os.path.getsize(p)
        sums.append(f"{digest}  {name}")
        assets.append({"os": os_, "arch": arch, "kind": kind, "url": f"https://github.com/{REPO}/releases/download/{tag}/{name}", "sha256": digest, "size": size})
    with open(os.path.join(a.dir, "SHA256SUMS.txt"), "w") as f:
        f.write("\n".join(sums) + "\n")

    major = int(a.version.split(".")[0])
    manifest = {"version": a.version, "date": date, "major": major, "notes": notes, "release_url": f"https://github.com/{REPO}/releases/tag/{tag}", "assets": assets}
    mpath = os.path.join(a.dir, "update-manifest.json")
    with open(mpath, "w") as f:
        json.dump(manifest, f, indent=2)
        f.write("\n")
    subprocess.run(["cargo", "run", "-q", "-p", "sayzap-keygen", "--", "sign-manifest", "--key", "@" + a.update_key, mpath], cwd=ROOT, check=True)
    print(f"signed {mpath}.sig")

    site = os.path.join(ROOT, "site", "src", "data", "release.json")
    rel = json.load(open(site))
    rel.update({"version": a.version, "tag": tag, "date": date, "prerelease": not a.final, "repo": REPO})
    by_file = {x["url"].rsplit("/", 1)[1]: x for x in assets}
    rel["assets"] = [{"os": os_, "label": label, "file": name, "size": by_file[name]["size"], "sha256": by_file[name]["sha256"]} for name, os_, _, _, label in FILES]
    with open(site, "w") as f:
        json.dump(rel, f, indent=2)
        f.write("\n")
    print(f"updated {os.path.relpath(site, ROOT)}")

    if a.publish:
        files = [os.path.join(a.dir, f) for f, *_ in FILES] + [os.path.join(a.dir, n) for n in ("SHA256SUMS.txt", "update-manifest.json", "update-manifest.json.sig")]
        cmd = ["gh", "release", "create", tag, "--repo", REPO, "--title", f"Sayzap {a.version}", "--notes", notes] + ([] if a.final else ["--prerelease"]) + files
        subprocess.run(cmd, check=True)


if __name__ == "__main__":
    main()
