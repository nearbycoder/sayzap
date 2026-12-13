#!/usr/bin/env python3
"""Prepares and optionally publishes a Sayzap release from the five platform installers.

    scripts/release/make-release.py --version 1.0.0 --dir <artifacts> \
        --update-key <seed file or env:VAR> [--notes notes.md] [--repo nearbycoder/sayzap] \
        [--publish] [--prerelease] [--no-site-update]

Writes into <artifacts>: SHA256SUMS.txt, update-manifest.json and update-manifest.json.sig
(signed with the update key via `sayzap-keygen sign-manifest`), and (unless --no-site-update)
updates site/src/data/release.json with each file's size and SHA-256. With --publish it creates
a normal GitHub Release (or pre-release if --prerelease) on --repo and uploads all assets.
"""
import argparse, datetime, hashlib, json, os, subprocess, sys, tempfile

DEFAULT_REPO = "nearbycoder/sayzap"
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
    ap.add_argument("--repo", default=DEFAULT_REPO, help="GitHub repo hosting the release")
    ap.add_argument("--update-key", help="file path or env:VAR_NAME with the update signing seed")
    ap.add_argument("--notes", help="Markdown release notes file")
    ap.add_argument("--publish", action="store_true")
    ap.add_argument("--publish-only", action="store_true", help="publish already-signed artifacts without re-hashing or re-signing")
    ap.add_argument("--prerelease", action="store_true", help="mark as pre-release instead of normal release")
    ap.add_argument("--no-site-update", action="store_true", help="skip modifying site/src/data/release.json")
    a = ap.parse_args()
    if not a.publish_only and not a.update_key:
        ap.error("--update-key is required unless --publish-only is specified")

    version = a.version.lstrip("v")
    tag = "v" + version
    repo = a.repo
    date = datetime.datetime.now(datetime.timezone.utc).date().isoformat()
    notes_path = a.notes
    if not notes_path:
        default_notes = os.path.join(ROOT, "packaging", "release-notes", f"{version}.md")
        if os.path.exists(default_notes):
            notes_path = default_notes
    if notes_path and os.path.exists(notes_path):
        with open(notes_path, encoding="utf-8") as f:
            notes = f.read().strip()
    else:
        notes = f"Sayzap {version}"

    missing = [f for f, *_ in FILES if not os.path.exists(os.path.join(a.dir, f))]
    if missing:
        sys.exit(f"missing in {a.dir}: {', '.join(missing)}")

    if not a.publish_only:
        assets, sums = [], []
        for name, os_, arch, kind, _ in FILES:
            p = os.path.join(a.dir, name)
            digest, size = sha256(p), os.path.getsize(p)
            sums.append(f"{digest}  {name}")
            assets.append({
                "os": os_,
                "arch": arch,
                "kind": kind,
                "url": f"https://github.com/{repo}/releases/download/{tag}/{name}",
                "sha256": digest,
                "size": size,
            })
        with open(os.path.join(a.dir, "SHA256SUMS.txt"), "w") as f:
            f.write("\n".join(sums) + "\n")

        major = int(version.split(".")[0])
        manifest = {
            "version": version,
            "date": date,
            "major": major,
            "notes": notes,
            "release_url": f"https://github.com/{repo}/releases/tag/{tag}",
            "assets": assets,
        }
        mpath = os.path.join(a.dir, "update-manifest.json")
        with open(mpath, "w") as f:
            json.dump(manifest, f, indent=2)
            f.write("\n")

        tmp_key = None
        try:
            if a.update_key.startswith("env:"):
                var = a.update_key[4:]
                val = os.environ.get(var, "").strip()
                if not val:
                    sys.exit(f"environment variable {var} is not set")
                fd, tmp_key = tempfile.mkstemp(prefix="sayzap-update-key-", suffix=".txt")
                os.chmod(tmp_key, 0o600)
                with os.fdopen(fd, "w") as kf:
                    kf.write(val + "\n")
                key_arg = "@" + tmp_key
            else:
                key_arg = "@" + a.update_key

            subprocess.run(
                ["cargo", "run", "-q", "-p", "sayzap-keygen", "--", "sign-manifest", "--key", key_arg, mpath],
                cwd=ROOT,
                check=True,
            )
        finally:
            if tmp_key and os.path.exists(tmp_key):
                os.unlink(tmp_key)
        print(f"signed {mpath}.sig")

        if not a.no_site_update:
            site = os.path.join(ROOT, "site", "src", "data", "release.json")
            with open(site, encoding="utf-8") as f:
                rel = json.load(f)
            existing_by_file = {item.get("file"): item for item in rel.get("assets", []) if isinstance(item, dict)}
            rel.update({"version": version, "tag": tag, "date": date, "prerelease": a.prerelease, "repo": repo})
            by_file = {x["url"].rsplit("/", 1)[1]: x for x in assets}
            updated_assets = []
            for name, os_, _, _, default_label in FILES:
                prev = existing_by_file.get(name, {})
                entry = {
                    "os": os_,
                    "label": prev.get("label", default_label),
                    "file": name,
                }
                if "minOs" in prev:
                    entry["minOs"] = prev["minOs"]
                entry["size"] = by_file[name]["size"]
                entry["sha256"] = by_file[name]["sha256"]
                updated_assets.append(entry)
            rel["assets"] = updated_assets
            with open(site, "w", encoding="utf-8") as f:
                json.dump(rel, f, indent=2)
                f.write("\n")
            print(f"updated {os.path.relpath(site, ROOT)}")

    if a.publish or a.publish_only:
        meta_files = ("SHA256SUMS.txt", "update-manifest.json", "update-manifest.json.sig")
        missing_meta = [n for n in meta_files if not os.path.exists(os.path.join(a.dir, n))]
        if missing_meta:
            sys.exit(f"missing release metadata in {a.dir}: {', '.join(missing_meta)}")
        files = [os.path.join(a.dir, f) for f, *_ in FILES] + [os.path.join(a.dir, n) for n in meta_files]
        tmp_notes = None
        try:
            fd, tmp_notes = tempfile.mkstemp(prefix="sayzap-release-notes-", suffix=".md")
            with os.fdopen(fd, "w", encoding="utf-8") as nf:
                nf.write(notes + "\n")
            # Replace if release already exists on re-run, otherwise create
            exists = subprocess.run(["gh", "release", "view", tag, "--repo", repo], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0
            if exists:
                subprocess.run(["gh", "release", "upload", tag, "--repo", repo, "--clobber"] + files, check=True)
                subprocess.run(
                    ["gh", "release", "edit", tag, "--repo", repo, "--title", f"Sayzap {version}", "--notes-file", tmp_notes]
                    + (["--prerelease"] if a.prerelease else ["--prerelease=false", "--latest"]),
                    check=True,
                )
            else:
                cmd = (
                    ["gh", "release", "create", tag, "--repo", repo, "--title", f"Sayzap {version}", "--notes-file", tmp_notes]
                    + (["--prerelease"] if a.prerelease else ["--latest"])
                    + files
                )
                subprocess.run(cmd, check=True)
        finally:
            if tmp_notes and os.path.exists(tmp_notes):
                os.unlink(tmp_notes)


if __name__ == "__main__":
    main()
