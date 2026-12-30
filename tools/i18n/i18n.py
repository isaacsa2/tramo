#!/usr/bin/env python3
"""The interface's texts and their translations (docs/TRANSLATING.md).

    python3 tools/i18n/i18n.py update        after texts changed in the code: brings locales/ up to date
    python3 tools/i18n/i18n.py check         the check CI runs
    python3 tools/i18n/i18n.py stats         how far each language is
    python3 tools/i18n/i18n.py add de        a new language: makes locales/de.po, to be translated

The texts are those of `tr("English")`, `trc("context", "English")` and `cmd!(icon, "English", ...)` in
`src/`. `locales/tramo.pot` lists them, `locales/<language>.po` holds a language's translations (gettext's
format, which Poedit, Weblate, Crowdin and the like read). Only Python's own library is used.
"""
import difflib, glob, os, re, sys

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
LOCALES = os.path.join(ROOT, "locales")
# Every text is translated in these (English is the text itself); the others may lag behind.
STANDARD = ["pt_BR", "ru"]
STR = r'"((?:[^"\\]|\\.)*)"'
TEXT = re.compile(
    r"\btr\(\s*" + STR + r"\s*,?\s*\)"
    r"|\btrc\(\s*" + STR + r"\s*,\s*" + STR + r"\s*,?\s*\)"
    r"|\bcmd!\(\s*[\w:]+\s*,\s*" + STR, re.S)
PLACEHOLDER = re.compile(r"\{[^{}]*\}|%[a-z]|%\{[^}]*\}")


def unescape_rust(t):
    t = re.sub(r"\\\n\s*", "", t)
    simple = {"n": "\n", "t": "\t", "r": "\r", "0": "\0"}

    def one(m):
        g = m.group(1)
        if g in simple:
            return simple[g]
        if g[0] == "u":
            return chr(int(g[2:-1], 16))
        if g[0] == "x":
            return chr(int(g[1:], 16))
        return g

    return re.sub(r"\\(u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)", one, t, flags=re.S)


def quote(t):
    return '"' + t.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\t", "\\t") + '"'


def unquote(t):
    return re.sub(r"\\(.)", lambda m: {"n": "\n", "t": "\t"}.get(m.group(1), m.group(1)), t)


def source_texts():
    """(context, English) of every text -> the files it is used in."""
    out = {}
    for f in sorted(glob.glob(os.path.join(ROOT, "src", "**", "*.rs"), recursive=True)):
        name = os.path.relpath(f, ROOT).replace(os.sep, "/")
        # (an example in a comment is no text of the program)
        code = re.sub(r"^\s*//.*$", "", open(f, encoding="utf8").read(), flags=re.M)
        for m in TEXT.finditer(code):
            a, ctx, b, c = m.groups()
            key = (unescape_rust(ctx or ""), unescape_rust(next(x for x in (a, b, c) if x is not None)))
            files = out.setdefault(key, [])
            if name not in files:
                files.append(name)
    return out


class Entry:
    def __init__(self, text="", fuzzy=False, comments=()):
        self.text, self.fuzzy, self.comments = text, fuzzy, list(comments)


def read_po(path):
    """The header, and (context, English) -> Entry."""
    header, out = "", {}
    cur, field = {}, None
    comments, fuzzy = [], False

    def finish():
        nonlocal header, cur, field, comments, fuzzy
        if "msgid" in cur:
            if cur["msgid"] == "" and "msgctxt" not in cur:
                header = cur.get("msgstr", "")
            else:
                key = (cur.get("msgctxt", ""), cur["msgid"])
                if key in out:
                    raise SystemExit(f"{path}: {key} is there twice")
                out[key] = Entry(cur.get("msgstr", ""), fuzzy, comments)
        cur, field, comments, fuzzy = {}, None, [], False

    for n, line in enumerate(open(path, encoding="utf8"), 1):
        line = line.strip()
        if not line:
            finish()
        elif line.startswith("#~"):
            continue
        elif line.startswith("#"):
            if "msgstr" in cur:
                finish()
            if line.startswith("#,"):
                fuzzy |= "fuzzy" in line
            elif line == "#" or line.startswith("# "):
                comments.append(line)
        else:
            m = re.fullmatch(r"(?:(msgctxt|msgid|msgstr)\s+)?" + STR, line)
            if not m:
                raise SystemExit(f"{path}:{n}: not understood: {line}")
            if m[1]:
                if m[1] in cur or (m[1] == "msgctxt" and cur):
                    finish()
                field = m[1]
                cur[field] = ""
            cur[field] += unquote(m[2])
    finish()
    return header, out


def write_po(path, header, keys, entries):
    lines = ['msgid ""', 'msgstr ""'] + [quote(h + "\n") for h in header.rstrip("\n").split("\n")]
    for (ctx, en), files in keys.items():
        e = entries.get((ctx, en)) or Entry()
        lines += [""] + e.comments + ["#: " + " ".join(files)]
        if e.fuzzy and e.text:
            lines.append("#, fuzzy")
        if ctx:
            lines.append("msgctxt " + quote(ctx))
        lines += ["msgid " + quote(en), "msgstr " + quote(e.text)]
    with open(path, "w", encoding="utf8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")


def header(lang):
    return "\n".join(["Project-Id-Version: Tramo", f"Language: {lang}", "MIME-Version: 1.0", "Content-Type: text/plain; charset=UTF-8", "Content-Transfer-Encoding: 8bit"])


def languages():
    return sorted(os.path.basename(p)[:-3] for p in glob.glob(os.path.join(LOCALES, "*.po")))


def po(lang):
    return os.path.join(LOCALES, lang + ".po")


def update():
    keys = source_texts()
    write_po(os.path.join(LOCALES, "tramo.pot"), header(""), keys, {})
    for lang in languages():
        head, have = read_po(po(lang))
        gone = [k for k in have if k not in keys and have[k].text]
        english = {}
        for k in gone:
            english.setdefault(k[1], k)
        for k in [k for k in keys if k not in have]:
            # the same English in another place, else one that was reworded: kept for the
            # translator to look at
            same = english.get(k[1]) or next((o for o in ((c, k[1]) for c in ("",)) if o in have), None)
            if not same and len(k[1]) > 12:
                near = difflib.get_close_matches(k[1], english, 1, 0.85)
                same = english[near[0]] if near else None
            if same and have[same].text and placeholders(k[1]) == placeholders(have[same].text):
                have[k] = Entry(have[same].text, True)
        write_po(po(lang), head or header(lang), keys, have)
    stats()


def add(lang):
    """A file with every text and no translation yet. The names are those `file()` in src/i18n.rs knows."""
    code = open(os.path.join(ROOT, "src", "i18n.rs"), encoding="utf8").read()
    known = dict(re.findall(r'lang!\((\w+), "([\w-]+)"', code))
    for k, name in re.findall(r'Lang::(\w+) => "(\w+)",', code):
        if k in known:
            known[k] = name
    if lang not in known.values() or lang == "en":
        raise SystemExit(f"{lang}: not a language the program knows ({', '.join(sorted(set(known.values()) - {'en'}))}).\nAnother one needs a row in src/i18n.rs first (docs/TRANSLATING.md).")
    if lang in languages():
        raise SystemExit(f"locales/{lang}.po is there already")
    write_po(po(lang), header(lang), source_texts(), {})
    print(f"locales/{lang}.po made: translate it, then run `check`")


def placeholders(t):
    return sorted(PLACEHOLDER.findall(t))


def stats():
    for lang in languages():
        have = read_po(po(lang))[1]
        done = sum(1 for e in have.values() if e.text and not e.fuzzy)
        look = sum(1 for e in have.values() if e.text and e.fuzzy)
        print(f"{lang:6} {100 * done / max(1, len(have)):5.1f} %   {done} done, {look} to look at, {len(have) - done - look} missing")


def check():
    keys, bad = source_texts(), []
    if set(read_po(os.path.join(LOCALES, "tramo.pot"))[1]) != set(keys):
        bad.append("locales/tramo.pot is out of date: run `python3 tools/i18n/i18n.py update`")
    for lang in STANDARD:
        if lang not in languages():
            bad.append(f"locales/{lang}.po is missing")
    for lang in languages():
        have = read_po(po(lang))[1]
        for k, e in have.items():
            if e.text and placeholders(k[1]) != placeholders(e.text):
                bad.append(f"{lang}: other placeholders than the English in {k[1]!r}")
        if lang in STANDARD:
            for k in keys:
                e = have.get(k)
                if not e or not e.text or e.fuzzy:
                    bad.append(f"{lang}: {'to look at' if e and e.text else 'no translation'}: {k[1]!r}" + (f" ({k[0]})" if k[0] else ""))
    for b in bad[:60]:
        print(b)
    if len(bad) > 60:
        print(f"... and {len(bad) - 60} more")
    print(f"{len(keys)} texts, {len(languages())} translations" + (f": {len(bad)} problems" if bad else ": in order"))
    return 1 if bad else 0


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "add":
        sys.exit(add(sys.argv[2]))
    what = {"update": update, "check": check, "stats": stats}.get(sys.argv[1] if len(sys.argv) == 2 else "")
    if not what:
        sys.exit(__doc__)
    sys.exit(what())
