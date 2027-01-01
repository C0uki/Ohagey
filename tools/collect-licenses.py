"""Write installer/THIRD-PARTY-LICENSES.txt (decision 0009).

    collect-licenses.py SETTINGS_APP_DIR

The licence texts of everything ohagey-setup.exe carries, which the installer
puts beside the program. Run it when a dependency is added or moved.

SETTINGS_APP_DIR is a built settings app: the `settings-app-release` artifact of
CI, or the build output. It says which .NET and NuGet packages went in, and
their licences are read from the local NuGet cache. The rest comes from GitHub
at the pinned revision, through `gh`.
"""

import json
import os
import re
import subprocess
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
OUTPUT = os.path.join(ROOT, "installer", "THIRD-PARTY-LICENSES.txt")
RULE = "=" * 78

# What neither Package.resolved nor the settings app knows about. The
# dictionaries are submodules of the converter. The emoji one has no licence
# file: its data/README.md names what it was made from, which is the three
# marked "emoji". SwiftyMarisa contains marisa-trie without its licence file.
OTHERS = [
    ("Microsoft SampleIME (Windows-classic-samples)", "microsoft/Windows-classic-samples", "main"),
    # The windows crates 0.101.0 and the standard library, in OhageyTSF.dll. Its
    # other crates only take part in the build (text-service/Cargo.lock).
    ("windows crates", "microsoft/windows-rs", "ac9f713f12ba61f08ad93636c7b5d602988b8320"),
    ("Rust standard library", "rust-lang/rust", "1.101.0"),
    ("azooKey dictionary", "azooKey/azooKey_dictionary_storage", "main"),
    ("Mozc (emoji readings)", "google/mozc", "master"),
    ("Unicode emoji data and CLDR (emoji)", "unicode-org/cldr", "main"),
    ("azooKey (emoji additions)", "azooKey/azooKey", "main"),
    ("marisa-trie (in SwiftyMarisa)", "s-yata/marisa-trie", "master"),
    ("llama.cpp", "azooKey/llama.cpp", "b4846"),
    ("Swift runtime", "swiftlang/swift", "swift-6.3.3-RELEASE"),
]


def github(path, *options):
    return subprocess.run(["gh", "api", path, *options], check=True, capture_output=True).stdout.decode("utf-8-sig")


def is_licence(path):
    name = path.rsplit("/", 1)[-1]
    return re.fullmatch(r"(licen[sc]e(-mit|-apache(-2\.0)?)?|copying|(third-party-)?notices?)(\.(txt|md))?", name, re.I)


def from_github(name, repository, revision, nested):
    if nested:
        tree = json.loads(github(f"repos/{repository}/git/trees/{revision}?recursive=1"))["tree"]
    else:
        tree = json.loads(github(f"repos/{repository}/contents/?ref={revision}"))
    paths = [entry["path"] for entry in tree if is_licence(entry["path"])]
    if not paths:
        sys.exit(f"{repository} has no licence file at {revision}")
    for path in paths:
        text = github(f"repos/{repository}/contents/{path}?ref={revision}", "-H", "Accept: application/vnd.github.raw")
        yield f"{name} - https://github.com/{repository} {revision} ({path})", text


def from_nuget(package, version):
    folder = os.path.join(os.path.expanduser("~"), ".nuget", "packages", package.lower(), version)
    names = [name for name in sorted(os.listdir(folder)) if is_licence(name)]
    if not names:
        sys.exit(f"{folder} has no licence file")
    for name in names:
        with open(os.path.join(folder, name), encoding="utf-8-sig") as file:
            yield f"{package} {version} ({name})", file.read()


def collect(settings_app):
    with open(os.path.join(settings_app, "OhageySettings.deps.json"), encoding="utf-8-sig") as file:
        libraries = dict(entry.split("/") for entry in json.load(file)["libraries"])
    with open(os.path.join(ROOT, "engine", "Package.resolved"), encoding="utf-8") as file:
        pins = json.load(file)["pins"]

    for other in OTHERS:
        yield from from_github(*other, nested=False)
    for pin in pins:
        repository = pin["location"].removeprefix("https://github.com/").removesuffix(".git")
        yield from from_github(pin["identity"], repository, pin["state"]["revision"], nested=True)
    runtime = libraries["runtimepack.Microsoft.NETCore.App.Runtime.win-x64"]
    yield from from_github(".NET runtime", "dotnet/runtime", f"v{runtime}", nested=False)
    for package in ("Microsoft.WindowsAppSDK", "Microsoft.Web.WebView2"):
        yield from from_nuget(package, libraries[package])


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    texts = list(collect(sys.argv[1]))
    with open(OUTPUT, "w", encoding="utf-8", newline="\n") as file:
        file.write("おはぎー (Ohagey) のインストーラに含まれる、第三者のソフトウェアのライセンス\n")
        for heading, text in texts:
            print(heading)
            file.write(f"\n{RULE}\n{heading}\n{RULE}\n\n{text.replace(chr(13), '').strip()}\n")


main()
