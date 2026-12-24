#!/usr/bin/env python3
"""
ARC Overdrive v5.0 — Reproducible PathOfBuilding-PoE2 Runtime & Trade 2 Sync Script.
Copies ONLY headless Lua engine + PoE 2 1.0 data (zero DDS/PNG art textures) from
pob2-runtime/upstream into pob2-runtime/bundle and validates official Trade 2 JSONs.
"""
from __future__ import annotations

import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import urllib.request
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RUNTIME_DIR = ROOT / "pob2-runtime"
UPSTREAM_DIR = RUNTIME_DIR / "upstream"
BUNDLE_DIR = RUNTIME_DIR / "bundle"
TRADE_STATS_PATH = RUNTIME_DIR / "trade2_stats.json"
TRADE_ITEMS_PATH = RUNTIME_DIR / "trade2_items.json"
NODE_NAMES_PATH = ROOT / "src-tauri" / "resources" / "poe2_node_names.json"

REPO_URL = "https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2.git"
BRANCH = "dev"
USER_AGENT = "ARC-Overdrive/5.0"


def run_git(args: list[str], cwd: Path | None = None) -> str:
    res = subprocess.run(
        ["git", *args],
        cwd=str(cwd) if cwd else None,
        capture_output=True,
        text=True,
        check=True,
    )
    return res.stdout.strip()


def ensure_upstream(refresh: bool = False) -> dict:
    if not UPSTREAM_DIR.exists():
        print(f"[sync] Cloning {REPO_URL} ({BRANCH})...")
        run_git(["clone", "--depth", "1", "--branch", BRANCH, REPO_URL, str(UPSTREAM_DIR)])
    elif refresh:
        print("[sync] Pulling latest upstream commits...")
        run_git(["pull", "--ff-only"], cwd=UPSTREAM_DIR)

    sha = run_git(["rev-parse", "HEAD"], cwd=UPSTREAM_DIR)
    commit_date = run_git(["show", "-s", "--format=%cI", "HEAD"], cwd=UPSTREAM_DIR)
    commit_msg = run_git(["show", "-s", "--format=%s", "HEAD"], cwd=UPSTREAM_DIR)
    return {"repo": REPO_URL, "branch": BRANCH, "commit": sha, "commitDate": commit_date, "subject": commit_msg}


def fetch_json_if_needed(url: str, dest: Path, force: bool = False) -> dict:
    if force or not dest.exists() or dest.stat().st_size < 1000:
        print(f"[sync] Fetching {url} -> {dest.name}")
        req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
        with urllib.request.urlopen(req, timeout=25) as resp:
            data = resp.read()
        dest.write_bytes(data)
    parsed = json.loads(dest.read_text(encoding="utf-8"))
    if "result" not in parsed or not isinstance(parsed["result"], list):
        raise ValueError(f"Unexpected Trade 2 JSON schema in {dest}")
    return parsed


def _match_long_bracket(text: str, pos: int) -> int | None:
    """If text[pos:] begins a Lua long bracket `[=*[`, return the number of `=` signs; else None."""
    if pos >= len(text) or text[pos] != "[":
        return None
    j = pos + 1
    while j < len(text) and text[j] == "=":
        j += 1
    if j < len(text) and text[j] == "[":
        return j - pos - 1
    return None


def _mask_lua(text: str) -> str:
    """Return a same-length string where comments and string interiors are replaced by spaces (preserving newlines).
    Exact character offsets match `text`, making every rewrite 100% immune to strings, long brackets, and comments.
    """
    n = len(text)
    out = list(text)
    i = 0
    while i < n:
        c = text[i]
        # Line or block comment
        if c == "-" and i + 1 < n and text[i + 1] == "-":
            eq = _match_long_bracket(text, i + 2)
            if eq is not None:
                close_seq = "]" + ("=" * eq) + "]"
                end = text.find(close_seq, i + 4 + eq)
                stop = (end + len(close_seq)) if end != -1 else n
                for k in range(i, stop):
                    if out[k] not in ("\r", "\n"):
                        out[k] = " "
                i = stop
                continue
            else:
                j = i
                while j < n and text[j] not in ("\r", "\n"):
                    out[j] = " "
                    j += 1
                i = j
                continue
        # Long string `[=*[ ... ]=*]`
        if c == "[":
            eq = _match_long_bracket(text, i)
            if eq is not None:
                close_seq = "]" + ("=" * eq) + "]"
                start_body = i + 2 + eq
                end = text.find(close_seq, start_body)
                stop = (end + len(close_seq)) if end != -1 else n
                # Mask the interior (and leave outer quotes/spaces so delimiters don't look like indexing)
                for k in range(i, stop):
                    if out[k] not in ("\r", "\n"):
                        out[k] = " "
                i = stop
                continue
        # Quoted string
        if c in ("'", '"'):
            quote = c
            j = i + 1
            while j < n:
                ch = text[j]
                if ch == "\\":
                    if out[j] not in ("\r", "\n"):
                        out[j] = " "
                    if j + 2 < n and text[j + 1] == "\r" and text[j + 2] == "\n":
                        # Escaped CRLF line continuation stays inside the quoted string
                        j += 3
                    else:
                        if j + 1 < n and out[j + 1] not in ("\r", "\n"):
                            out[j + 1] = " "
                        j += 2
                    continue
                if ch == quote:
                    j += 1
                    break
                if ch in ("\r", "\n"):
                    break
                out[j] = " "
                j += 1
            i = j
            continue
        i += 1
    return "".join(out)


COMPOUND_RE = re.compile(
    r"""(?P<prefix>(?:^|(?<=\bdo\b)|(?<=\bthen\b)|(?<=\belse\b)|;)[ \t]*)"""
    r"""(?P<lhs>[A-Za-z_][A-Za-z0-9_]*(?:\.[A-Za-z_][A-Za-z0-9_]*|\[[^\]\r\n]+\])*)[ \t]*"""
    r"""(?P<op>\+=|-=|\*=|/=|%=|\.\.=)[ \t]*"""
    r"""(?P<rhs>[^\r\n]*?)(?=[ \t]*(?:\b(?:elseif|else|end)\b|;|\r?$))"""
)
CONST_RE = re.compile(r"^([ \t]*)const([ \t]+[A-Za-z_])")


def _find_lhs_start(masked: str, q_pos: int) -> int:
    """Walk backwards from '?' on masked code to locate the start of the receiver expression."""
    i = q_pos - 1
    while i >= 0 and masked[i] in " \t":
        i -= 1
    while i >= 0:
        ch = masked[i]
        if ch in ")]":
            close_ch = ch
            open_ch = "(" if ch == ")" else "["
            depth = 1
            i -= 1
            while i >= 0 and depth > 0:
                if masked[i] == close_ch:
                    depth += 1
                elif masked[i] == open_ch:
                    depth -= 1
                i -= 1
            # Continue if preceded by identifier, dot, colon, or adjacent `)`/`]` (e.g. f()[1]?.x or a:b()?.c)
            if i >= 0 and (masked[i].isalnum() or masked[i] in "_.:)]"):
                continue
            break
        elif ch.isalnum() or ch in "_.:":
            i -= 1
        else:
            break
    return i + 1


def _find_bracket_end(masked: str, open_pos: int) -> int:
    """Find index immediately after the matching closing bracket/paren/brace using masked text."""
    open_ch = masked[open_pos]
    close_ch = {"[": "]", "(": ")", "{": "}"}[open_ch]
    depth = 1
    i = open_pos + 1
    while i < len(masked) and depth > 0:
        if masked[i] == open_ch:
            depth += 1
        elif masked[i] == close_ch:
            depth -= 1
        i += 1
    return i


def _consume_postfix_chain(raw: str, masked: str, start: int) -> tuple[list[str], int]:
    """Consume an entire optional-chaining postfix chain starting at the first `?.`.
    Returns `(segments, end_pos)` where each segment is a postfix chunk to apply after a nil check,
    so `a?.b.c?.d[1]:m(x)` yields segments `[".b.c", ".d[1]:m(x)"]` and short-circuits cleanly!
    """
    n = len(raw)
    i = start
    segments: list[str] = []
    cur_parts: list[str] = []

    def consume_one_access(pos: int, after_qdot: bool) -> tuple[str | None, int]:
        if pos >= n:
            return None, pos
        # After `?.`, we expect `[expr]`, `:method(args)`, `(args)`, or `ident`
        if after_qdot:
            if masked[pos] == "[":
                end_p = _find_bracket_end(masked, pos)
                return raw[pos:end_p], end_p
            if masked[pos] == "(":
                end_p = _find_bracket_end(masked, pos)
                return raw[pos:end_p], end_p
            if masked[pos] == ":":
                m = re.match(r":[ \t]*([A-Za-z_][A-Za-z0-9_]*)[ \t]*\(", masked[pos:])
                if m:
                    lparen = pos + m.end() - 1
                    end_p = _find_bracket_end(masked, lparen)
                    return raw[pos:end_p], end_p
                return None, pos
            m = re.match(r"([A-Za-z_][A-Za-z0-9_]*)", masked[pos:])
            if m:
                end_p = pos + m.end()
                return "." + raw[pos:end_p], end_p
            return None, pos

        # Regular postfix continuation: `.ident`, `[expr]`, `:method(args)`, `(args)`
        if masked[pos] == "." and (pos + 1 >= n or masked[pos + 1] != "."):
            m = re.match(r"\.([A-Za-z_][A-Za-z0-9_]*)", masked[pos:])
            if m:
                end_p = pos + m.end()
                return raw[pos:end_p], end_p
            return None, pos
        if masked[pos] == "[":
            end_p = _find_bracket_end(masked, pos)
            return raw[pos:end_p], end_p
        if masked[pos] == "(":
            end_p = _find_bracket_end(masked, pos)
            return raw[pos:end_p], end_p
        if masked[pos] == ":" and (pos + 1 >= n or masked[pos + 1] != ":"):
            m = re.match(r":[ \t]*([A-Za-z_][A-Za-z0-9_]*)[ \t]*\(", masked[pos:])
            if m:
                lparen = pos + m.end() - 1
                end_p = _find_bracket_end(masked, lparen)
                return raw[pos:end_p], end_p
            return None, pos
        return None, pos

    while i < n:
        if masked[i : i + 2] == "?.":
            if cur_parts:
                segments.append("".join(cur_parts))
                cur_parts = []
            tok, nxt = consume_one_access(i + 2, after_qdot=True)
            if tok is None:
                break
            cur_parts.append(tok)
            i = nxt
        elif cur_parts:
            tok, nxt = consume_one_access(i, after_qdot=False)
            if tok is None:
                break
            cur_parts.append(tok)
            i = nxt
        else:
            break

    if cur_parts:
        segments.append("".join(cur_parts))
    return segments, i


def _rewrite_optional_chaining(raw: str, masked: str) -> tuple[str, int]:
    """Rewrite Pluto optional chaining (`a?.b.c`, `a?.[k].x`, `a?:m()`) safely with full chain short-circuiting."""
    changes = 0
    for _ in range(16):
        q_pos = masked.find("?.")
        if q_pos < 0:
            break
        lhs_start = _find_lhs_start(masked, q_pos)
        lhs = raw[lhs_start:q_pos]
        segments, end_pos = _consume_postfix_chain(raw, masked, q_pos)
        if not segments:
            break

        body_stmts = []
        for idx, seg in enumerate(segments):
            body_stmts.append("if _o == nil then return nil end")
            if idx < len(segments) - 1:
                body_stmts.append(f"_o = _o{seg}")
            else:
                body_stmts.append(f"return _o{seg}")
        repl = f"((function(_o) {' '.join(body_stmts)} end)({lhs}))"

        raw = raw[:lhs_start] + repl + raw[end_pos:]
        masked = _mask_lua(raw)
        changes += 1
    return raw, changes


def _rewrite_short_lambdas(raw: str, masked: str) -> tuple[str, int]:
    """Rewrite Pluto short lambdas `|a, b| -> expr` safely using balanced delimiter scanning."""
    changes = 0
    lam_head_re = re.compile(r"\|([A-Za-z0-9_,\s.]*)\|[ \t]*->[ \t]*")
    for _ in range(16):
        m = lam_head_re.search(masked)
        if not m:
            break
        params = raw[m.start(1) : m.end(1)]
        expr_start = m.end()
        # Scan masked from expr_start until a top-level delimiter (`,`, `}`, `)`, `;`, newline)
        depth_p = depth_b = depth_k = 0
        i = expr_start
        n = len(masked)
        while i < n:
            ch = masked[i]
            if ch in ("\r", "\n"):
                break
            if ch == "(":
                depth_p += 1
            elif ch == ")":
                if depth_p == 0:
                    break
                depth_p -= 1
            elif ch == "{":
                depth_b += 1
            elif ch == "}":
                if depth_b == 0:
                    break
                depth_b -= 1
            elif ch == "[":
                depth_k += 1
            elif ch == "]":
                if depth_k == 0:
                    break
                depth_k -= 1
            elif ch in (",", ";") and depth_p == 0 and depth_b == 0 and depth_k == 0:
                break
            i += 1
        expr = raw[expr_start:i].rstrip(" \t")
        # Preserve trailing whitespace (or comment) after expr
        trail_start = expr_start + len(expr)
        repl = f"function({params}) return {expr} end"
        raw = raw[: m.start()] + repl + raw[trail_start:]
        masked = _mask_lua(raw)
        changes += 1
    return raw, changes


def _rewrite_continues(text: str, masked: str) -> tuple[str, int]:
    """Rewrite Pluto `continue` statements inside loops into LuaJIT `goto __arc_cont_N`
    using full-file lexical masking, `do...end` tracking, function boundaries, and exact token offsets.
    """
    if "continue" not in masked:
        return text, 0

    tok_re = re.compile(r"\b(?:function|for|while|repeat|do|if|until|end|continue)\b")
    ident_re = re.compile(r"\b[A-Za-z_][A-Za-z0-9_]*\b")
    stack: list[dict] = []
    expect_loop_do = False
    loop_label_counter = 0
    edits: list[tuple[int, int, str]] = []
    changes = 0

    for m in tok_re.finditer(masked):
        s, e = m.start(), m.end()
        t = m.group(0)
        # Skip member access like `obj.end`, `obj.do`, `obj.continue`, `obj:continue`
        prev_ch = masked[s - 1] if s > 0 else ""
        if prev_ch in (".", ":"):
            continue
        if t in ("for", "while"):
            stack.append({"kind": "loop", "label": None, "repeat_body_start": None})
            expect_loop_do = True
        elif t == "repeat":
            stack.append({"kind": "repeat", "label": None, "repeat_body_start": e})
            expect_loop_do = False
        elif t == "do":
            if expect_loop_do:
                expect_loop_do = False
            else:
                stack.append({"kind": "block", "label": None, "repeat_body_start": None})
        elif t == "if":
            stack.append({"kind": "block", "label": None, "repeat_body_start": None})
        elif t == "function":
            stack.append({"kind": "function", "label": None, "repeat_body_start": None})
        elif t == "continue":
            # Skip `goto continue`, `::continue::`, `local continue`, or assignments/calls like `continue = ...`
            before = masked[max(0, s - 16) : s]
            after = masked[e : min(len(masked), e + 8)]
            if (
                re.search(r"\b(?:goto|local)[ \t]+$", before)
                or before.endswith("::")
                or after.startswith("::")
                or re.match(r"^[ \t]*(?:=|\()", after)
            ):
                continue
            loop_entry = None
            for item in reversed(stack):
                if item["kind"] == "function":
                    break
                if item["kind"] in ("loop", "repeat"):
                    loop_entry = item
                    break
            if loop_entry is not None:
                if loop_entry["label"] is None:
                    loop_label_counter += 1
                    loop_entry["label"] = f"__arc_cont_{loop_label_counter}"
                edits.append((s, e, f"goto {loop_entry['label']}"))
                changes += 1
        elif t in ("end", "until"):
            if stack:
                popped = stack.pop()
                lbl = popped["label"]
                if lbl:
                    if popped["kind"] == "loop":
                        edits.append((s, s, f"::{lbl}:: "))
                    elif popped["kind"] == "repeat":
                        # Only wrap `repeat` body in `do ... end` if a `local` was declared in the
                        # body AND none of the body's `local` identifiers are referenced by the `until`
                        # condition (LuaJIT keeps `repeat` locals in scope inside `until cond`).
                        wrap_do = False
                        body_start = popped["repeat_body_start"]
                        if body_start is not None:
                            body_str = masked[body_start:s]
                            until_slice = masked[e : min(len(masked), e + 256)]
                            nl_idx = len(until_slice)
                            for nl_ch in ("\n", "\r"):
                                pos_nl = until_slice.find(nl_ch)
                                if pos_nl != -1 and pos_nl < nl_idx:
                                    nl_idx = pos_nl
                            until_tail = until_slice[:nl_idx]
                            body_locals: list[str] = []
                            saw_any_local = False
                            collecting_locals = False
                            expect_comma = False
                            last_end = 0
                            for bm in ident_re.finditer(body_str):
                                bs, be = bm.start(), bm.end()
                                w = bm.group(0)
                                is_member = bs > 0 and body_str[bs - 1] in (".", ":")
                                if collecting_locals:
                                    if is_member:
                                        collecting_locals = False
                                    elif not expect_comma:
                                        if w == "function":
                                            last_end = be
                                            continue
                                        body_locals.append(w)
                                        expect_comma = True
                                        last_end = be
                                        continue
                                    elif body_str[last_end:bs].strip() == ",":
                                        body_locals.append(w)
                                        last_end = be
                                        continue
                                    else:
                                        collecting_locals = False
                                if not collecting_locals and not is_member and w == "local":
                                    saw_any_local = True
                                    collecting_locals = True
                                    expect_comma = False
                                    last_end = be
                            has_body_local = saw_any_local or bool(body_locals)
                            until_idents = set(ident_re.findall(until_tail))
                            used_in_until = any(nm in until_idents for nm in body_locals)
                            if has_body_local and not used_in_until:
                                wrap_do = True
                                edits.append((body_start, body_start, " do"))
                        if wrap_do:
                            edits.append((s, s, f"::{lbl}:: end "))
                        else:
                            edits.append((s, s, f"::{lbl}:: "))

    if not edits:
        return text, 0

    # Apply edits in reverse offset order so earlier offsets stay valid
    out = text
    for s, e, rep in sorted(edits, key=lambda x: (x[0], x[1]), reverse=True):
        out = out[:s] + rep + out[e:]
    return out, changes


def normalize_lua_pluto_syntax(text: str) -> tuple[str, int]:
    """Rewrite SimpleGraphic/Pluto LuaJIT extensions (`const`, `+=`, `?.`, `|x|->`, `continue`) to standard LuaJIT 2.1."""
    # Quick bypass if file uses none of the Pluto extensions
    if not any(tok in text for tok in ("const ", "+=", "-=", "*=", "/=", "%=", "..=", "?.", "->", "continue")):
        return text, 0

    masked_full = _mask_lua(text)
    raw_lines = text.splitlines(keepends=True)
    masked_lines = masked_full.splitlines(keepends=True)

    out_lines: list[str] = []
    changes = 0

    for raw_ln, m_ln in zip(raw_lines, masked_lines):
        eol = "\r\n" if raw_ln.endswith("\r\n") else ("\n" if raw_ln.endswith("\n") else "")
        body = raw_ln[: -len(eol)] if eol else raw_ln
        m_body = m_ln[: -len(eol)] if eol else m_ln

        if not m_body.strip():
            out_lines.append(raw_ln)
            continue

        # 1. `const x = ...` -> `local x = ...` (only when `const` is in unmasked code)
        if CONST_RE.match(m_body):
            m_const = CONST_RE.match(m_body)
            body = body[: m_const.end(1)] + "local" + body[m_const.end(1) + 5 :]
            m_body = _mask_lua(body)
            changes += 1

        # 2. Pluto short lambda `|a, b| -> expr` -> `function(a, b) return expr end`
        if "->" in m_body and "|" in m_body:
            body, lam_n = _rewrite_short_lambdas(body, m_body)
            if lam_n:
                m_body = _mask_lua(body)
                changes += lam_n

        # 3. Optional chaining (`?.`, `?.[k]`, `?.:m()`, full chain short-circuit)
        if "?." in m_body:
            body, opt_n = _rewrite_optional_chaining(body, m_body)
            if opt_n:
                m_body = _mask_lua(body)
                changes += opt_n

        # 4. Compound assignment (`+=`, `-=`, `*=`, `/=`, `%=`, `..=`) matched on masked text!
        if any(tok in m_body for tok in ("+=", "-=", "*=", "/=", "%=", "..=")):
            for _ in range(4):
                m_op = COMPOUND_RE.search(m_body)
                if not m_op:
                    break
                lhs = body[m_op.start("lhs") : m_op.end("lhs")]
                op = body[m_op.start("op") : m_op.end("op") - 1]
                rhs_raw = body[m_op.start("rhs") : m_op.end("rhs")]
                rhs_stripped = rhs_raw.rstrip(" \t")
                # Check if trailing comment exists in raw rhs that was masked out as spaces
                m_rhs_end = m_op.end("rhs")
                # Find any trailing comment start in original body from m_op.start("rhs") to m_rhs_end
                raw_tail = body[m_op.end("rhs") :]
                m_rhs_seg = m_body[m_op.start("rhs") : m_op.end("rhs")]
                trimmed_len = len(m_rhs_seg.rstrip(" \t"))
                rhs_code = body[m_op.start("rhs") : m_op.start("rhs") + trimmed_len]
                after_rhs = body[m_op.start("rhs") + trimmed_len : m_op.end("rhs")] + raw_tail
                prefix = body[m_op.start("prefix") : m_op.end("prefix")]
                body = (
                    body[: m_op.start()]
                    + f"{prefix}{lhs} = {lhs} {op} ({rhs_code})"
                    + after_rhs
                )
                m_body = _mask_lua(body)
                changes += 1

        out_lines.append(body + eol)

    joined = "".join(out_lines)
    # 5. Loop `continue` -> `goto __arc_cont_N`
    if "continue" in joined:
        joined, cont_n = _rewrite_continues(joined, _mask_lua(joined))
        changes += cont_n
    return joined, changes


def copy_lua_tree(src_root: Path, dst_root: Path, rel_paths: list[str]) -> tuple[int, int, dict[str, int]]:
    count = 0
    total_bytes = 0
    normalized_files: dict[str, int] = {}

    def copy_one(src_file: Path, rel_path: Path) -> None:
        nonlocal count, total_bytes
        dst = dst_root / rel_path
        dst.parent.mkdir(parents=True, exist_ok=True)
        if src_file.suffix == ".lua":
            with src_file.open("r", encoding="utf-8", errors="surrogateescape", newline="") as f:
                raw = f.read()
            fixed, n_chg = normalize_lua_pluto_syntax(raw)
            if n_chg > 0:
                with dst.open("w", encoding="utf-8", errors="surrogateescape", newline="") as f:
                    f.write(fixed)
                normalized_files[str(rel_path).replace("\\", "/")] = n_chg
            else:
                shutil.copy2(src_file, dst)
        else:
            shutil.copy2(src_file, dst)
        count += 1
        total_bytes += dst.stat().st_size

    for rel in rel_paths:
        src = src_root / rel
        if not src.exists():
            continue
        if src.is_file():
            copy_one(src, Path(rel))
        else:
            for p in src.rglob("*.lua"):
                copy_one(p, p.relative_to(src_root))
    return count, total_bytes, normalized_files


def patch_calc_setup_offhand_matrix(src: str) -> tuple[str, bool]:
    """Auto-apply Omen's PoE 2 1.0.1 CalcSetup.lua offhand override matrix (1-to-1 mirror of updater.rs)."""
    if "OMEN_V860_OFFHAND_MATRIX" in src:
        return src, False

    v720_marker = "-- OMEN_V720_OFFHAND_MATRIX"
    start_needle = (
        "local overrideTwoHand = override.repItem and override.repItem.base.type "
        "and not (env.data.weaponTypeInfo[override.repItem.base.type] or {}).oneHand"
    )
    end_needle = "local allowOffHand = "
    if_not_allow = "if not allowOffHand then"

    v720_pos = src.find(v720_marker)
    if v720_pos != -1:
        nl = src.rfind("\n", 0, v720_pos)
        line_start = nl + 1 if nl != -1 else 0
        indent = ""
        for ch in src[line_start:v720_pos]:
            if ch in ("\t", " "):
                indent += ch
            else:
                break
        if_rel = src.find(if_not_allow, v720_pos)
        if if_rel == -1 or (if_rel - v720_pos) > 4000:
            return src, False
        be_nl = src.rfind("\n", 0, if_rel)
        block_end = be_nl + 1 if be_nl != -1 else if_rel
        if block_end <= line_start or not src[line_start:block_end].rstrip().endswith("end"):
            return src, False
    else:
        if 'repType ~= "Sceptre"' in src:
            return src, False
        start_pos = src.find(start_needle)
        if start_pos == -1:
            return src, False
        nl = src.rfind("\n", 0, start_pos)
        line_start = nl + 1 if nl != -1 else 0
        indent = ""
        for ch in src[line_start:start_pos]:
            if ch in ("\t", " "):
                indent += ch
            else:
                break
        end_abs = src.find(end_needle, start_pos)
        if end_abs == -1 or (end_abs - start_pos) > 2500:
            return src, False
        end_nl = src.find("\n", end_abs)
        block_end = end_nl + 1 if end_nl != -1 else len(src)

    if not src[block_end:].lstrip().startswith(if_not_allow):
        return src, False

    eol = "\r\n" if "\r\n" in src else "\n"
    patch_lines = [
        "-- OMEN_V860_OFFHAND_MATRIX: Sceptre 1H + Bow/Quiver + Quarterstaff/Warstaff + Shield subtypes offhand rules",
        'if override.repItem and override.repItem.base and override.repSlotName and override.repSlotName:match("^Weapon 1") and slotName == override.repSlotName:gsub("^Weapon 1", "Weapon 2") and item and item.base then',
        "\tlocal repBase = override.repItem.base",
        "\tlocal repType = repBase.type",
        "\tlocal offBase = item.base",
        "\tlocal offType = offBase.type or item.type",
        '\tlocal offIsShield = (offType == "Shield" or offType == "Buckler" or offType == "Tower Shield" or offType == "Crest Shield" or offType == "Targe" or (offBase.tags and offBase.tags.shield == true))',
        '\tlocal isTwoHand = (repType ~= "Sceptre") and (',
        "\t\t(repBase.tags and repBase.tags.twohand == true)",
        '\t\tor repType == "Staff"',
        '\t\tor repType == "Quarterstaff"',
        '\t\tor repType == "Talisman"',
        '\t\tor repType == "Trap"',
        '\t\tor repType == "Crossbow"',
        '\t\tor repType == "Bow"',
        "\t\tor (env.data.weaponTypeInfo[repType] ~= nil and not env.data.weaponTypeInfo[repType].oneHand)",
        "\t)",
        "\tlocal allowOffHand = false",
        "\tif isTwoHand then",
        '\t\tlocal allowLordOfTheWilds = lordOfTheWilds and repType == "Talisman" and offType == "Sceptre" and item.rarity ~= "UNIQUE" and item.rarity ~= "RELIC"',
        '\t\tlocal allowInstrumentsOfPower = instrumentsOfPower and repType == "Staff" and repBase.subType ~= "Warstaff" and offType == "Focus"',
        '\t\tlocal allowGiantsBlood = giantsBlood and offType ~= "Quiver" and (repType == "Two Hand Sword" or repType == "Two Hand Axe" or repType == "Two Hand Mace")',
        '\t\t\tand (offIsShield or offType == "Focus" or offType == "Sceptre"',
        '\t\t\t\tor (offBase.tags and offBase.tags.one_hand_weapon and offType ~= "Spear")',
        "\t\t\t\tor (offBase.tags and (offBase.tags.axe or offBase.tags.mace or offBase.tags.sword)))",
        '\t\tlocal allowArcaneArchery = weaponFlagState.arcaneArchery and repType == "Bow" and offType == "Wand"',
        '\t\tlocal allowQuiver = (repType == "Bow" and offType == "Quiver")',
        "\t\tallowOffHand = allowLordOfTheWilds or allowInstrumentsOfPower or allowGiantsBlood or allowQuiver or allowArcaneArchery",
        "\telse",
        '\t\tallowOffHand = (offIsShield or offType == "Focus" or offType == "Sceptre")',
        '\t\t\tor (offBase.tags and offBase.tags.one_hand_weapon and repType ~= "Wand" and repType ~= "Sceptre" and offType ~= "Spear")',
        '\t\t\tor (giantsBlood and offBase.tags and (offBase.tags.axe or offBase.tags.mace or offBase.tags.sword) and repType ~= "Wand" and repType ~= "Sceptre")',
        "\tend",
    ]
    replacement = "".join(f"{indent}{pl}{eol}" for pl in patch_lines)
    return src[:line_start] + replacement + src[block_end:], True


def regenerate_poe2_node_names(tree_lua_path: Path, dest_json_path: Path) -> int:
    """Regenerate src-tauri/resources/poe2_node_names.json directly from bundle/src/TreeData/1_0/tree.lua."""
    text = tree_lua_path.read_text(encoding="utf-8")
    # Anchor to the top-level `\tnodes={` table (NOT nested `\t\t\tnodes={` inside `groups={}`).
    m_nodes = re.search(r"^\tnodes\s*=\s*\{\r?\n", text, re.M)
    if not m_nodes:
        raise ValueError(f"Could not find top-level nodes={{ table in {tree_lua_path}")
    m_end = re.search(r"^\t\}[,\r\n]", text[m_nodes.end() :], re.M)
    if not m_end:
        raise ValueError(f"Could not find closing brace for top-level nodes={{ in {tree_lua_path}")
    nodes_block = text[m_nodes.end() : m_nodes.end() + m_end.start()]

    id_re = re.compile(r"^\t\t\[(\d+)\]\s*=\s*\{$")
    name_re = re.compile(r'^\t\t\tname\s*=\s*"((?:[^"\\]|\\.)*)",?$')

    entries: dict[str, str] = {}
    cur_id: str | None = None
    for line in nodes_block.splitlines():
        m_id = id_re.match(line)
        if m_id:
            cur_id = m_id.group(1)
            continue
        if line.startswith("\t\t}"):
            cur_id = None
            continue
        if cur_id is not None:
            m_name = name_re.match(line)
            if m_name:
                raw_nm = m_name.group(1)
                if "\\" in raw_nm:
                    raw_nm = (
                        raw_nm.replace('\\"', '"')
                        .replace("\\'", "'")
                        .replace("\\n", " ")
                        .replace("\\t", " ")
                        .replace("\\\\", "\\")
                    )
                nm = raw_nm.strip()
                if nm:
                    entries[cur_id] = nm

    if len(entries) < 3000:
        raise ValueError(
            f"Refusing to overwrite {dest_json_path}: parsed only {len(entries)} passive node names from {tree_lua_path}"
        )

    ordered = dict(sorted(entries.items(), key=lambda kv: int(kv[0])))
    dest_json_path.parent.mkdir(parents=True, exist_ok=True)
    dest_json_path.write_text(
        json.dumps(ordered, ensure_ascii=False, separators=(",", ":")),
        encoding="utf-8",
    )
    return len(ordered)


def build_bundle(git_meta: dict, refresh_trade: bool = False) -> dict:
    if BUNDLE_DIR.exists():
        shutil.rmtree(BUNDLE_DIR)
    BUNDLE_DIR.mkdir(parents=True, exist_ok=True)

    # Copy pure Lua engine + full PoE 2 Data + 1_0 Passive Tree + legion + runtime/lua
    src_up = UPSTREAM_DIR / "src"
    top_luas = [f"src/{p.name}" for p in src_up.glob("*.lua")]
    rel_targets = [
        "manifest.xml",
        *top_luas,
        "src/Modules",
        "src/Classes",
        "src/Data",
        "src/TreeData/1_0",
        "src/TreeData/legion",
        "runtime/lua",
    ]
    # Also include 0_4 and 0_5 tree.lua so slightly older PoB2 share codes import cleanly
    for old_ver in ("0_4", "0_5"):
        old_tree = UPSTREAM_DIR / "src" / "TreeData" / old_ver / "tree.lua"
        if old_tree.exists():
            rel_targets.append(f"src/TreeData/{old_ver}/tree.lua")

    lua_count, lua_bytes, normalized_files = copy_lua_tree(UPSTREAM_DIR, BUNDLE_DIR, rel_targets)

    # Auto-patch CalcSetup.lua with OMEN_V860_OFFHAND_MATRIX so shipped bundle always has the offhand fix
    calc_setup_path = BUNDLE_DIR / "src" / "Modules" / "CalcSetup.lua"
    if calc_setup_path.exists():
        with calc_setup_path.open("r", encoding="utf-8", errors="surrogateescape", newline="") as f:
            raw_calc = f.read()
        patched_calc, patched_ok = patch_calc_setup_offhand_matrix(raw_calc)
        if patched_ok:
            before_sz = calc_setup_path.stat().st_size
            with calc_setup_path.open("w", encoding="utf-8", errors="surrogateescape", newline="") as f:
                f.write(patched_calc)
            after_sz = calc_setup_path.stat().st_size
            lua_bytes += after_sz - before_sz
            normalized_files["src/Modules/CalcSetup.lua"] = normalized_files.get("src/Modules/CalcSetup.lua", 0) + 1

    # Regenerate src-tauri/resources/poe2_node_names.json directly from bundle/src/TreeData/1_0/tree.lua
    tree_lua_path = BUNDLE_DIR / "src" / "TreeData" / "1_0" / "tree.lua"
    node_name_count = regenerate_poe2_node_names(tree_lua_path, NODE_NAMES_PATH)

    # Validate & bundle Trade 2 schemas
    stats_json = fetch_json_if_needed("https://www.pathofexile.com/api/trade2/data/stats", TRADE_STATS_PATH, refresh_trade)
    items_json = fetch_json_if_needed("https://www.pathofexile.com/api/trade2/data/items", TRADE_ITEMS_PATH, refresh_trade)

    shutil.copy2(TRADE_STATS_PATH, BUNDLE_DIR / "trade2_stats.json")
    shutil.copy2(TRADE_ITEMS_PATH, BUNDLE_DIR / "trade2_items.json")

    stat_entries = sum(len(g.get("entries", [])) for g in stats_json["result"])
    item_entries = sum(len(g.get("entries", [])) for g in items_json["result"])

    # Compute deterministic integrity hashes for core files
    core_checks = {}
    for rel in (
        "src/HeadlessWrapper.lua",
        "src/Modules/CalcOffence.lua",
        "src/Modules/CalcDefence.lua",
        "src/Modules/ModParser.lua",
        "src/Classes/TradeQueryGenerator.lua",
        "src/Data/Misc.lua",
        "src/TreeData/1_0/tree.lua",
        "trade2_stats.json",
    ):
        fp = BUNDLE_DIR / rel
        if not fp.exists():
            raise FileNotFoundError(f"Missing critical PoB2 file: {rel}")
        core_checks[rel] = hashlib.sha256(fp.read_bytes()).hexdigest()[:16]

    manifest = {
        "schemaVersion": 1,
        "syncedAtUtc": datetime.now(timezone.utc).isoformat(),
        "upstream": git_meta,
        "bundle": {
            "luaFileCount": lua_count,
            "luaTotalBytes": lua_bytes,
            "luaTotalMB": round(lua_bytes / (1024 * 1024), 2),
            "normalizedCompoundOpFiles": normalized_files,
            "nodeNameEntries": node_name_count,
            "tradeStatGroups": len(stats_json["result"]),
            "tradeStatEntries": stat_entries,
            "tradeItemGroups": len(items_json["result"]),
            "tradeItemEntries": item_entries,
        },
        "coreSha256": core_checks,
    }
    (BUNDLE_DIR / "manifest.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    return manifest


def main() -> int:
    refresh = "--refresh" in sys.argv
    git_meta = ensure_upstream(refresh=refresh)
    manifest = build_bundle(git_meta, refresh_trade=refresh)
    print(json.dumps(manifest, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
