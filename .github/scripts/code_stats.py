#!/usr/bin/env python3
"""Line counts for a change, as a Markdown table for the Actions job summary.

    python3 .github/scripts/code_stats.py --base origin/main

Compares HEAD with its merge-base against --base and prints, per part of the repo, how many lines
of code and of comments were added and removed, plus the size of each part at HEAD. Blank lines
are not counted. Rust tests are told apart from the code they test: a `#[cfg(test)] mod … { }`
block and a `tests.rs` file count as tests even though they live under api/src.

Standard library only, so the workflow needs no setup step.
"""

import argparse
import re
import subprocess
import sys
from collections import defaultdict

# (key, label), in the order the table lists them.
AREAS = [
    ("api", "API 程式 `api/src`"),
    ("api_test", "API 測試（內嵌測試＋`api/tests`）"),
    ("migration", "資料庫 migrations"),
    ("web", "前端程式 `web/src`"),
    ("web_test", "前端測試"),
    ("css", "CSS"),
    ("memory", "記憶服務 `memory-sidecar`"),
    ("memory_test", "記憶服務測試"),
]
LABEL = dict(AREAS)

CODE, COMMENT, BLANK = "code", "comment", "blank"


def git(*args: str, check: bool = True) -> str:
    out = subprocess.run(
        ["git", "-c", "core.quotePath=false", *args],
        capture_output=True, text=True, errors="replace", check=False,
    )
    if check and out.returncode != 0:
        sys.exit(f"git {' '.join(args)} failed: {out.stderr.strip()}")
    return out.stdout


def area_of(path: str) -> str | None:
    """Which row a file counts toward; None for files the table leaves out (docs, assets, …)."""
    name = path.rsplit("/", 1)[-1]
    if path.startswith("api/src/") and path.endswith(".rs"):
        return "api_test" if name == "tests.rs" or name.endswith("_tests.rs") else "api"
    if path.startswith("api/tests/") and path.endswith(".rs"):
        return "api_test"
    if path.startswith("api/migrations/") and path.endswith(".sql"):
        return "migration"
    if path.startswith("web/src/"):
        if path.endswith(".css"):
            return "css"
        if path.endswith((".ts", ".tsx")):
            test = "/__tests__/" in path or path.startswith("web/src/test/") or ".test." in name
            return "web_test" if test else "web"
    if path.startswith("memory-sidecar/") and path.endswith(".py"):
        return "memory_test" if name.startswith("test_") else "memory"
    return None


# ---------------------------------------------------------------- per-line classification

CHAR_LITERAL = re.compile(r"'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]{1,6}\}|.)|[^\\'\n])'")
RAW_STRING = re.compile(r'(?:b|c)?r(#*)"')
TEST_MOD = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{")


def rust_lines(text: str) -> list[tuple[str, bool]]:
    """(kind, is_test) for each line of a Rust file.

    A small lexer: it skips strings, raw strings, char literals and (nested) block comments so
    that braces inside them do not move the depth that tells where a test module ends.
    """
    lines = text.split("\n")
    has_code = [False] * len(lines)
    has_comment = [False] * len(lines)
    depth_at = [0] * len(lines)

    depth = 0
    i, line, n = 0, 0, len(text)
    block = 0  # nesting of /* */
    string = None  # None, '"' for a normal string, or the closing '"###' of a raw string
    depth_at[0] = 0
    while i < n:
        c = text[i]
        if c == "\n":
            line += 1
            if line < len(lines):
                depth_at[line] = depth
            i += 1
            continue
        if block:
            has_comment[line] = True
            if text.startswith("/*", i):
                block += 1
                i += 2
            elif text.startswith("*/", i):
                block -= 1
                i += 2
            else:
                i += 1
            continue
        if string is not None:
            has_code[line] = True
            if string == '"':
                if c == "\\":
                    # A `\` at the end of a line continues the string: leave the newline to
                    # the top of the loop so the line count stays right.
                    i += 1 if text.startswith("\n", i + 1) else 2
                    continue
                if c == '"':
                    string = None
                i += 1
            elif text.startswith(string, i):
                i += len(string)
                string = None
            else:
                i += 1
            continue
        if c.isspace():
            i += 1
            continue
        if text.startswith("//", i):
            has_comment[line] = True
            end = text.find("\n", i)
            i = n if end < 0 else end
            continue
        if text.startswith("/*", i):
            has_comment[line] = True
            block = 1
            i += 2
            continue
        has_code[line] = True
        prev = text[i - 1] if i else " "
        if c in "rbc" and not (prev.isalnum() or prev == "_"):
            raw = RAW_STRING.match(text, i)
            if raw:
                string = '"' + raw.group(1)
                i = raw.end()
                continue
        if c == '"':
            string = '"'
            i += 1
            continue
        if c == "'":
            lit = CHAR_LITERAL.match(text, i)
            i = lit.end() if lit else i + 1  # no match: a lifetime such as 'a
            continue
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
        i += 1

    # A `#[cfg(test)]` attribute on a `mod … {` makes everything up to its closing brace a test.
    test = [False] * len(lines)
    k = 0
    while k < len(lines):
        if lines[k].strip() == "#[cfg(test)]":
            j = k + 1
            while j < len(lines) and lines[j].strip().startswith("#["):
                j += 1
            if j < len(lines) and TEST_MOD.match(lines[j]):
                outer = depth_at[k]
                end = j + 1
                while end < len(lines) and depth_at[end] > outer:
                    end += 1
                # `end` is the first line that starts back at the outer depth: the one after `}`.
                for m in range(k, end):
                    test[m] = True
                k = end
                continue
        k += 1

    kinds = [
        CODE if has_code[m] else COMMENT if has_comment[m] else BLANK for m in range(len(lines))
    ]
    return list(zip(kinds, test))


def c_like_lines(text: str, line_comment: str | None) -> list[str]:
    """Kinds for TypeScript, CSS and SQL: whole-line comments and /* */ blocks; the rest is code."""
    kinds = []
    in_block = False
    for raw in text.split("\n"):
        s = raw.strip()
        if in_block:
            if "*/" in s:
                in_block = False
                rest = s.split("*/", 1)[1].strip().lstrip("}").strip()
                kinds.append(CODE if rest else COMMENT)
            else:
                kinds.append(COMMENT)
        elif not s:
            kinds.append(BLANK)
        elif line_comment and s.startswith(line_comment):
            kinds.append(COMMENT)
        elif s.startswith(("/*", "{/*")):
            if "*/" in s:
                rest = s.split("*/", 1)[1].strip().lstrip("}").strip()
                kinds.append(CODE if rest else COMMENT)
            else:
                in_block = True
                kinds.append(COMMENT)
        else:
            kinds.append(CODE)
    return kinds


def classify(path: str, text: str) -> list[tuple[str, str]]:
    """(area, kind) for each line of a file that has an area."""
    area = area_of(path)
    if path.endswith(".rs"):
        out = []
        for kind, is_test in rust_lines(text):
            out.append(("api_test" if is_test else area, kind))
        return out
    if path.endswith(".py"):
        kinds = [
            BLANK if not s.strip() else COMMENT if s.strip().startswith("#") else CODE
            for s in text.split("\n")
        ]
    elif path.endswith(".sql"):
        kinds = c_like_lines(text, "--")
    elif path.endswith(".css"):
        kinds = c_like_lines(text, None)
    else:
        kinds = c_like_lines(text, "//")
    return [(area, k) for k in kinds]


# ---------------------------------------------------------------- diff and totals

HUNK = re.compile(r"^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@")


def changed_lines(base: str, head: str):
    """Yield (old_path, new_path, removed line numbers, added line numbers) per changed file."""
    diff = git("diff", "-M", "-U0", "--no-color", "--no-ext-diff", base, head)
    old = new = None
    removed: list[int] = []
    added: list[int] = []
    for line in diff.split("\n"):
        if line.startswith("diff --git "):
            if old or new:
                yield old, new, removed, added
            old = new = None
            removed, added = [], []
        elif line.startswith("--- "):
            p = line[4:].rstrip("\t")
            old = None if p == "/dev/null" else p[2:]
        elif line.startswith("+++ "):
            p = line[4:].rstrip("\t")
            new = None if p == "/dev/null" else p[2:]
        elif line.startswith("@@"):
            m = HUNK.match(line)
            if m:
                a, b, c, d = m.groups()
                removed.extend(range(int(a), int(a) + (1 if b is None else int(b))))
                added.extend(range(int(c), int(c) + (1 if d is None else int(d))))
    if old or new:
        yield old, new, removed, added


def blob(rev: str, path: str) -> str:
    return git("show", f"{rev}:{path}", check=False)


def diff_counts(base: str, head: str):
    """counts[area][kind] = [added, removed]."""
    counts = defaultdict(lambda: defaultdict(lambda: [0, 0]))
    for old, new, removed, added in changed_lines(base, head):
        for rev, path, numbers, side in ((base, old, removed, 1), (head, new, added, 0)):
            if not path or not numbers or area_of(path) is None:
                continue
            lines = classify(path, blob(rev, path))
            for number in numbers:
                if 0 < number <= len(lines):
                    area, kind = lines[number - 1]
                    if kind != BLANK:
                        counts[area][kind][side] += 1
    return counts


def totals(head: str):
    """sizes[area][kind] for every tracked file at head."""
    sizes = defaultdict(lambda: defaultdict(int))
    for path in git("ls-tree", "-r", "--name-only", head).split("\n"):
        if path and area_of(path) is not None:
            for area, kind in classify(path, blob(head, path)):
                sizes[area][kind] += 1
    return sizes


# ---------------------------------------------------------------- report

def num(n: int) -> str:
    return f"{n:,}"


def delta(pair) -> str:
    added, removed = pair
    if not added and not removed:
        return "—"
    net = added - removed
    sign = "+" if net > 0 else "−" if net < 0 else "±"
    return f"+{num(added)} −{num(removed)}（淨 {sign}{num(abs(net))}）"


def report(base_label: str, merge_base: str, counts, sizes) -> str:
    out = [
        "### 程式碼行數",
        "",
        f"和 {base_label}（`{merge_base[:7]}`）比較的改動，空行不算。"
        "Rust 的 `#[cfg(test)]` 模組和 `tests.rs` 算在測試。",
        "",
        "| 區塊 | 程式碼 | 註解 | 改完後的程式碼／註解 |",
        "|---|---:|---:|---:|",
    ]
    sum_counts = {CODE: [0, 0], COMMENT: [0, 0]}
    sum_sizes = {CODE: 0, COMMENT: 0}
    for key, label in AREAS:
        c = counts.get(key, {})
        s = sizes.get(key, {})
        for kind in (CODE, COMMENT):
            sum_counts[kind][0] += c.get(kind, [0, 0])[0]
            sum_counts[kind][1] += c.get(kind, [0, 0])[1]
            sum_sizes[kind] += s.get(kind, 0)
        if not c and not s:
            continue
        out.append(
            f"| {label} | {delta(c.get(CODE, [0, 0]))} | {delta(c.get(COMMENT, [0, 0]))} "
            f"| {num(s.get(CODE, 0))}／{num(s.get(COMMENT, 0))} |"
        )
    out.append(
        f"| **合計** | **{delta(sum_counts[CODE])}** | {delta(sum_counts[COMMENT])} "
        f"| {num(sum_sizes[CODE])}／{num(sum_sizes[COMMENT])} |"
    )
    return "\n".join(out) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--base", required=True, help="branch or commit to compare against")
    parser.add_argument("--head", default="HEAD")
    parser.add_argument("--label", help="how the table names the base (default: --base)")
    args = parser.parse_args()
    merge_base = git("merge-base", args.base, args.head).strip()
    print(report(
        args.label or f"`{args.base}`",
        merge_base,
        diff_counts(merge_base, args.head),
        totals(args.head),
    ))


if __name__ == "__main__":
    main()
