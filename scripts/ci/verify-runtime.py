#!/usr/bin/env python3
"""Verify production runtime functions with pinned Verus and negative controls.

Each contract is one declaration file, proofs/<name>.json, beside its Verus
template proofs/<name>.rs. See docs/verified-runtime.md.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
import importlib.util
import json
import os
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[2]
SCHEMA = "asagiri.runtime-proof.v2"
INDEX = "docs/verified-contracts.md"
RUNNERS = ("scripts/ci/verify-runtime.py", "scripts/ci/verify-ipam.py", "scripts/ci/verus.json")
NAME = re.compile(r"[a-z0-9][a-z0-9-]*\Z")
LABEL = re.compile(r"[a-z0-9_][a-z0-9_-]*\Z")
MARKER = re.compile(r"/\* EXECUTABLE_(BODY|ITEMS)(?::([a-z0-9_][a-z0-9_-]*))? \*/")
CONTRACT_KEYS = {
    "summary", "source", "signature", "sources", "minimum_verified", "negative_diagnostics",
    "annotations", "mutants", "trusted", "retired_tests",
}
# Diagnostics that only the prover emits. Compile errors, VIR errors, solver
# timeouts and resource exhaustion never count as a rejected mutant.
PROOF_DIAGNOSTICS = {
    "postcondition not satisfied", "precondition not satisfied",
    "possible arithmetic underflow/overflow", "assertion failed",
    "invariant not satisfied before loop", "invariant not satisfied at end of loop body",
    "decreases not satisfied at end of loop", "could not prove termination",
    "precondition not met: index in bounds for this access",
}
# Constructs that make Verus trust instead of prove. Each occurrence in a
# template, annotation or bound production text must be listed under "trusted".
TRUST_HOLES = {
    "assume(": r"\bassume\s*\(",
    "admit(": r"\badmit\s*\(",
    "assume_new": r"\bassume_new\b",
    "external_body": r"\bexternal_body\b",
    "external_fn_specification": r"\bexternal_fn_specification\b",
    "assume_specification": r"\bassume_specification\b",
    "#[verifier::external": r"#\s*!?\s*\[\s*verifier\s*(?:::\s*|\(\s*)external",
    "#[verifier::exec_allows_no_decreases_clause]": r"\bexec_allows_no_decreases_clause\b",
    "#[verifier::truncate]": r"#\s*\[\s*verifier\s*(?:::\s*|\(\s*)truncate\b",
}
# Production text is compiled by rustc and by Verus from the same bytes; these
# would let the two builds see different code or different values.
DIVERGENT = re.compile(
    r"\bcfg\s*!|#\s*!?\s*\[\s*cfg(?:_attr)?\b|\b(?:include|include_str|include_bytes|env|option_env|"
    r"line|column|file|module_path|macro_rules)\s*!"
)
SPEC_CLAUSE = re.compile(r"\b(requires|ensures|recommends|decreases|returns|opens_invariants|no_unwind)\b")
VISIBILITY = re.compile(r"^(\s*)pub(?:\((?:crate|super|self)\))? ", re.MULTILINE)


def support():
    spec = importlib.util.spec_from_file_location("asagiri_ipam_verifier", ROOT / "scripts/ci/verify-ipam.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


# ---------------------------------------------------------------- contracts

def discover(root=ROOT):
    """Every proofs/*.json, sorted by name: there is no central list to edit."""
    return sorted((path.stem, path) for path in (root / "proofs").glob("*.json"))


def _strings(value, what):
    if not isinstance(value, list) or not value or not all(isinstance(item, str) and item for item in value):
        raise ValueError(what + " must be a nonempty list of strings")
    return value


def normalize(name, raw):
    """Validate one declaration and return it in the multi-source form."""
    if not NAME.match(name):
        raise ValueError("Contract name must be lowercase words joined by hyphens: " + name)
    if not isinstance(raw, dict) or set(raw) - CONTRACT_KEYS:
        raise ValueError(name + ": unknown contract keys " + str(sorted(set(raw) - CONTRACT_KEYS)))
    if not isinstance(raw.get("summary"), str) or not raw["summary"].strip() or "\n" in raw["summary"]:
        raise ValueError(name + ": summary must be one sentence on one line")
    if ("sources" in raw) == ("source" in raw or "signature" in raw):
        raise ValueError(name + ": give either source and signature, or sources")
    if "sources" in raw:
        sources = raw["sources"]
        if not isinstance(sources, list) or not sources:
            raise ValueError(name + ": sources must be a nonempty list")
        for item in sources:
            if not isinstance(item, dict) or set(item) != {"source", "signature", "marker"}:
                raise ValueError(name + ": each source needs exactly source, signature and marker")
            if not isinstance(item["marker"], str) or not LABEL.match(item["marker"]):
                raise ValueError(name + ": marker must be a lowercase label")
        sources = [dict(item, body="/* EXECUTABLE_BODY:%s */" % item["marker"],
                        items="/* EXECUTABLE_ITEMS:%s */" % item["marker"]) for item in sources]
    else:
        sources = [{
            "source": raw.get("source"), "signature": raw.get("signature"), "marker": None,
            "body": "/* EXECUTABLE_BODY */", "items": "/* EXECUTABLE_ITEMS */",
        }]
    paths = [item["source"] for item in sources]
    for item in sources:
        if not isinstance(item["source"], str) or not item["source"].endswith(".rs") or ".." in item["source"]:
            raise ValueError(name + ": source must be a repository-relative .rs path")
        if not isinstance(item["signature"], str) or not item["signature"].endswith(" {"):
            raise ValueError(name + ": signature must be the exact production line ending in ' {'")
        item["function"] = function_name(item["signature"])
    if len(set(paths)) != len(paths) or len({item["marker"] for item in sources}) != len(sources):
        raise ValueError(name + ": sources and markers must be unique")
    if len({item["function"] for item in sources}) != len(sources):
        raise ValueError(name + ": bound functions must have distinct names")

    def bound(entry, what):
        source = entry.get("source")
        if source is None:
            if len(sources) != 1:
                raise ValueError(name + ": " + what + " must name its source in a multi-source contract")
            return paths[0]
        if source not in paths:
            raise ValueError(name + ": " + what + " names an unbound source " + str(source))
        return source

    minimum = raw.get("minimum_verified")
    if not isinstance(minimum, int) or isinstance(minimum, bool) or minimum < len(sources) + 1:
        raise ValueError(name + ": minimum_verified must count every bound function and a witness")
    diagnostics = _strings(raw.get("negative_diagnostics"), name + ": negative_diagnostics")
    if set(diagnostics) - PROOF_DIAGNOSTICS:
        raise ValueError(name + ": not a prover diagnostic: " + str(sorted(set(diagnostics) - PROOF_DIAGNOSTICS)))
    annotations = []
    for entry in raw.get("annotations", []):
        if not isinstance(entry, dict) or set(entry) - {"anchor", "file", "source"} or not {"anchor", "file"} <= set(entry):
            raise ValueError(name + ": each annotation needs anchor and file (and source when several)")
        if not isinstance(entry["anchor"], str) or not entry["anchor"]:
            raise ValueError(name + ": annotation anchor must be nonempty text")
        if not isinstance(entry["file"], str) or not entry["file"].startswith("proofs/") or ".." in entry["file"]:
            raise ValueError(name + ": annotation files live under proofs/")
        annotations.append({"anchor": entry["anchor"], "file": entry["file"], "source": bound(entry, "annotation")})
    mutants = raw.get("mutants")
    if not isinstance(mutants, list) or len(mutants) < 2:
        raise ValueError(name + ": at least two mutants are required")
    names = set()
    for entry in mutants:
        if not isinstance(entry, dict) or set(entry) - {"name", "before", "after", "source"} \
                or not {"name", "before", "after"} <= set(entry):
            raise ValueError(name + ": each mutant needs name, before and after (and source when several)")
        if not isinstance(entry["name"], str) or not NAME.match(entry["name"]) or entry["name"] in names \
                or entry["name"] == "production":
            raise ValueError(name + ": mutant names must be unique lowercase labels other than production")
        if not isinstance(entry["before"], str) or not isinstance(entry["after"], str) \
                or not entry["before"] or entry["before"] == entry["after"]:
            raise ValueError(name + ": mutant " + entry["name"] + " must change nonempty production text")
        names.add(entry["name"])
    trusted = raw.get("trusted", [])
    if not isinstance(trusted, list):
        raise ValueError(name + ": trusted must be a list")
    for entry in trusted:
        if not isinstance(entry, dict) or set(entry) != {"pattern", "file", "reason"} \
                or entry["pattern"] not in TRUST_HOLES or not str(entry["reason"]).strip():
            raise ValueError(name + ": trusted entries need a known pattern, its file and a reason")
    retired = raw.get("retired_tests")
    if not isinstance(retired, list):
        raise ValueError(name + ": retired_tests must be a list (it may be empty)")
    for entry in retired:
        if not isinstance(entry, dict) or set(entry) != {"test", "covered_by"} \
                or not isinstance(entry["test"], str) or entry["test"].count("::") < 2 \
                or not isinstance(entry["covered_by"], str) or not entry["covered_by"].strip():
            raise ValueError(name + ": retired tests need test (crate::module::name) and covered_by")
    return {
        "name": name, "summary": raw["summary"], "sources": sources, "minimum_verified": minimum,
        "negative_diagnostics": tuple(diagnostics), "annotations": annotations,
        "mutants": [{"name": m["name"], "before": m["before"], "after": m["after"],
                     "source": bound(m, "mutant " + m["name"])} for m in mutants],
        "trusted": trusted, "retired_tests": retired, "template": "proofs/" + name + ".rs",
    }


def load_contracts(root=ROOT):
    contracts, raw = {}, {}
    for name, path in discover(root):
        data = path.read_bytes()
        raw[name] = data
        contracts[name] = normalize(name, json.loads(data))
    if not contracts:
        raise ValueError("No proof contracts found under proofs/*.json")
    return contracts, raw


def input_paths(contracts):
    paths = set(RUNNERS) | {INDEX}
    for name, contract in contracts.items():
        paths.update(("proofs/" + name + ".json", contract["template"]))
        paths.update(item["source"] for item in contract["sources"])
        paths.update(entry["file"] for entry in contract["annotations"])
        paths.update(retired_test_file(entry["test"]) for entry in contract["retired_tests"])
    return paths


# ------------------------------------------------------------ source binding

def function_name(signature):
    match = re.search(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)\s*[<(]", signature)
    if match is None:
        raise ValueError("Signature does not declare a function: " + signature)
    return match.group(1)


def code_only(text):
    """Blank out comments and string, byte and char literals, keeping offsets,
    so that bracket counting sees only Rust tokens."""
    out, index, size = list(text), 0, len(text)

    def blank(start, end):
        for at in range(start, end):
            if out[at] != "\n":
                out[at] = " "

    while index < size:
        char = text[index]
        if text.startswith("//", index):
            end = text.find("\n", index)
            end = size if end < 0 else end
            blank(index, end)
            index = end
        elif text.startswith("/*", index):
            depth, end = 1, index + 2
            while depth and end < size:
                if text.startswith("/*", end):
                    depth, end = depth + 1, end + 2
                elif text.startswith("*/", end):
                    depth, end = depth - 1, end + 2
                else:
                    end += 1
            blank(index, end)
            index = end
        elif re.match(r'b?r(#*)"', text[index:index + 260]) and (index == 0 or not (text[index - 1].isalnum() or text[index - 1] == "_")):
            match = re.match(r'b?r(#*)"', text[index:])
            close = '"' + match.group(1)
            end = text.find(close, index + match.end())
            end = size if end < 0 else end + len(close)
            blank(index, end)
            index = end
        elif char == '"':
            end = index + 1
            while end < size and text[end] != '"':
                end += 2 if text[end] == "\\" else 1
            blank(index, end + 1)
            index = end + 1
        elif char == "'":
            match = re.match(r"'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]+\}|.)|[^\\'\n])'", text[index:])
            if match:
                blank(index, index + match.end())
                index += match.end()
            else:
                index += 1  # a lifetime or label
        else:
            index += 1
    return "".join(out)


def _balanced(text, opening="{", closing="}"):
    """Depth of brackets in Rust text, ignoring comments and literals."""
    code = code_only(text)
    return code.count(opening) - code.count(closing)


def closes_once(text):
    """True when the braces in text never close below the starting depth and end balanced."""
    depth = 0
    for char in code_only(text):
        depth += (char == "{") - (char == "}")
        if depth < 0:
            return False
    return depth == 0


LINT_ONLY = re.compile(r"#\[allow\(clippy::[a-z0-9_]+\)\]")


def items(region):
    """Check the item region before the verified function: plain consts and
    derived enums and structs only (comments and `#[allow(clippy::..)]` are
    allowed). Returns its text."""
    code = code_only(region).splitlines()
    index = 0
    while index < len(code):
        if not code[index].strip() or LINT_ONLY.fullmatch(code[index]):
            index += 1  # blank, only a comment, or a lint level that changes no behavior
            continue
        while code[index].startswith("#[derive(") and code[index].rstrip().endswith(")]"):
            index += 1
            while index < len(code) and not code[index].strip():
                index += 1  # a documentation comment between attribute and item
            if index == len(code):
                raise ValueError("Derive attribute without an item")
        start = index
        head = code[start]
        match = re.match(r"(?:pub(?:\((?:crate|super|self)\))? )?(const|enum|struct) ", head)
        if match is None or re.match(r"(?:\S+ )?const fn\b", head):
            raise ValueError("Only module documentation, plain const items and derived enum or struct "
                             "definitions may precede the verified function: " + head.strip())
        depth = 0
        while True:
            text = code[index]
            if index != start and text.lstrip().startswith("#"):
                raise ValueError("Attributes inside a bound item are not allowed: " + text.strip())
            for char in text:
                depth += (char in "([{") - (char in ")]}")
            index += 1
            stripped = text.rstrip()
            if depth == 0 and (stripped.endswith(";") or (match.group(1) != "const" and stripped.endswith("}"))):
                break
            if index == len(code):
                raise ValueError("Unterminated item before the verified function: " + head.strip())
    return region.strip("\n")


def executable(source, signature):
    """Return (items, body) of the source file that the verified function occupies."""
    if source.count(signature) != 1:
        raise ValueError("Production signature changed; review the runtime proof contract")
    prefix, rest = source.split(signature)
    lines = prefix.splitlines(keepends=True)
    docs = 0
    while docs < len(lines) and (not lines[docs].strip() or lines[docs].startswith("//!")):
        docs += 1
    region = "".join(lines[docs:])
    if any(line.startswith("//!") for line in lines[docs:]):
        raise ValueError("Module documentation must precede bound items")
    if not rest.endswith("}\n"):
        raise ValueError("The verified function must occupy its source file")
    bound = items(region) if region.strip() else ""
    if not rendered_items(bound).strip():
        bound = ""  # lint levels alone: nothing for the proof to bind
    body = rest[:-2].strip("\n")
    if not closes_once(body):
        raise ValueError("The verified function must occupy its source file")
    for text in (bound, body):
        found = DIVERGENT.search(text)
        if found:
            raise ValueError("Production text would compile differently under Verus: " + found.group(0))
    return bound, body


def rendered_items(bound):
    """Item visibility is irrelevant to the proof and pub(super) cannot exist in a
    single-file crate; a lint level changes no behavior and is left out; every
    other byte is inserted unchanged."""
    kept = [line for line in bound.splitlines() if not LINT_ONLY.fullmatch(line)]
    return VISIBILITY.sub(r"\1", "\n".join(kept))


def _normal(text):
    text = re.sub(r"\s+", " ", text).strip()
    return re.sub(r"\s*([(),:<>\[\]&])\s*", r"\1", text)


def _return_arrow(header):
    """Index of the function's own `->`, the one right after its parameter
    list; an arrow inside a generic bound or a parameter type is not it."""
    name = re.search(r"\bfn\s+[A-Za-z_][A-Za-z0-9_]*", header)
    at = name.end() if name else 0
    angle = 0
    while at < len(header):
        if header.startswith("->", at):
            at += 2
            continue
        angle += (header[at] == "<") - (header[at] == ">")
        if header[at] == "(" and angle == 0:
            break
        at += 1
    depth = 0
    while at < len(header):
        depth += (header[at] == "(") - (header[at] == ")")
        at += 1
        if depth == 0:
            break
    rest = header[at:]
    return at + rest.index("->") if rest.lstrip().startswith("->") else -1


def _ghost_return(header):
    """Drop a named return `-> (result: T)` to `-> T`."""
    arrow = _return_arrow(header)
    if arrow < 0:
        return header
    tail = header[arrow + 2:].strip()
    match = re.match(r"\(\s*[A-Za-z_][A-Za-z0-9_]*\s*:", tail)
    if match:
        depth = 0
        for close, char in enumerate(tail):
            depth += (char == "(") - (char == ")")
            if depth == 0:
                tail = (tail[match.end():close] + tail[close + 1:]).strip()
                break
    return header[:arrow] + "-> " + tail


def check_template_function(template, item):
    """The marker must be the whole body of the one template function whose
    signature equals the production signature (ghost return names aside)."""
    fname = item["function"]
    definitions = [m.start() for m in re.finditer(r"\bfn\s+" + fname + r"\s*[<(]", template)]
    if len(definitions) != 1:
        raise ValueError("The template must define " + fname + " exactly once")
    start = definitions[0]
    at = template.index(item["body"])
    if at < start or template[at - 2:at] != "{\n" or template[at + len(item["body"]):][:2] != "\n}":
        raise ValueError("The production body marker must be the entire body of " + fname)
    header_and_spec = template[start:at - 2]
    if _balanced(header_and_spec) or _balanced(header_and_spec, "(", ")"):
        raise ValueError("The production body marker must be the entire body of " + fname)
    clause = SPEC_CLAUSE.search(header_and_spec)
    header = header_and_spec[:clause.start()] if clause else header_and_spec
    production = re.sub(r"^pub(?:\([^)]*\))? ", "", item["signature"][:-2])
    if _normal(_ghost_return(header)) != _normal(production):
        raise ValueError("Template signature of " + fname + " differs from production: " + _normal(header))
    return header_and_spec


def properties(template, item):
    """Top-level ensures clauses of a bound function."""
    spec = check_template_function(template, item)
    clause = re.search(r"\bensures\b", spec)
    if clause is None:
        return 0
    text = spec[clause.end():]
    stop = re.search(r"\b(decreases|returns|opens_invariants|no_unwind|recommends|requires)\b", text)
    text = text[:stop.start()] if stop else text
    count, depth, current = 0, 0, ""
    for char in text:
        depth += (char in "([{") - (char in ")]}")
        if char == "," and depth == 0:
            count += bool(current.strip())
            current = ""
        else:
            current += char
    return count + bool(current.strip())


def check_markers(template, contract):
    expected = []
    for item in contract["sources"]:
        expected.append(item["body"])
    found = [m.group(0) for m in MARKER.finditer(template)]
    if template.count("EXECUTABLE_") != len(found):
        raise ValueError("Malformed insertion marker in the template")
    bodies = [marker for marker in found if "_BODY" in marker]
    if sorted(bodies) != sorted(expected) or len(set(found)) != len(found):
        raise ValueError("The proof must contain exactly one production body insertion per bound function")
    for marker in found:
        if "_ITEMS" in marker and marker not in {item["items"] for item in contract["sources"]}:
            raise ValueError("Item marker without a bound source: " + marker)


def check_witness(template, contract):
    """A concrete, asserted call of every bound function establishes non-vacuity."""
    match = re.search(r"\bfn\s+main\s*\(\s*\)\s*\{", template)
    if match is None:
        raise ValueError("The template needs fn main() with concrete witnesses")
    depth, end = 1, match.end()
    while depth and end < len(template):
        depth += (template[end] == "{") - (template[end] == "}")
        end += 1
    block = template[match.end():end]
    if not re.search(r"\bassert\s*\(", block):
        raise ValueError("The witnesses in fn main() must assert a concrete result")
    for item in contract["sources"]:
        if not re.search(r"\b" + item["function"] + r"\s*\(", block):
            raise ValueError("fn main() must call " + item["function"] + " with concrete arguments")


def annotate(body, annotations):
    annotated = body
    for anchor, insertion in annotations:
        if annotated.count(anchor) != 1:
            raise ValueError("Proof annotation must identify one source location")
        annotated = annotated.replace(anchor, insertion)
    recovered = annotated
    for anchor, insertion in reversed(annotations):
        recovered = recovered.replace(insertion, anchor)
    if recovered != body:
        raise ValueError("Proof instrumentation changed executable code")
    return annotated


def render_contract(contract, sources, template, annotations):
    """sources: {path: text}; annotations: {path: text}. Returns the generated file."""
    check_markers(template, contract)
    insert = {}
    for item in contract["sources"]:
        bound, body = executable(sources[item["source"]], item["signature"])
        check_template_function(template, item)
        steps = [(entry["anchor"], annotations[entry["file"]].rstrip("\n"))
                 for entry in contract["annotations"] if entry["source"] == item["source"]]
        insert[item["body"]] = annotate(body, steps)
        has_marker = template.count(item["items"]) == 1
        if bool(bound) != has_marker:
            raise ValueError(item["source"] + (": bound items need " if bound else ": no items for ") + item["items"])
        if bound:
            insert[item["items"]] = rendered_items(bound)
    # One pass: inserted production text is never searched for markers.
    return MARKER.sub(lambda match: insert[match.group(0)], template)


def trust_holes(texts):
    """texts: {origin: text} -> sorted [(pattern, origin, count)]."""
    holes = []
    for origin, text in sorted(texts.items()):
        for pattern, expression in TRUST_HOLES.items():
            count = len(re.findall(expression, text))
            if count:
                holes.append((pattern, origin, count))
    return sorted(holes)


def check_trusted(contract, holes):
    allowed = {(entry["pattern"], entry["file"]) for entry in contract["trusted"]}
    found = {(pattern, origin) for pattern, origin, _ in holes}
    if found - allowed:
        pattern, origin = sorted(found - allowed)[0]
        raise ValueError(contract["name"] + ": " + origin + " contains " + pattern
                         + " (a trust hole); list it under trusted with a reason or remove it")
    if allowed - found:
        raise ValueError(contract["name"] + ": stale trusted entry " + str(sorted(allowed - found)[0]))


# ------------------------------------------------------------ retired tests

def resolve_test(test, root=ROOT):
    """crate::module::...::name -> (file that held the test, inline modules in it)."""
    parts = test.split("::")
    crates = root / "crates"
    matches = [folder for folder in sorted(crates.iterdir()) if folder.name.replace("-", "_") == parts[0]] \
        if crates.is_dir() else []
    if len(matches) != 1:
        raise ValueError("Retired test names an unknown crate: " + test)
    directory = matches[0] / "src"
    current = next((directory / name for name in ("lib.rs", "main.rs") if (directory / name).exists()), None)
    if current is None:
        raise ValueError("Retired test crate has no root module: " + test)
    modules = parts[1:-1]
    while modules:
        if (directory / (modules[0] + ".rs")).exists():
            current, directory = directory / (modules[0] + ".rs"), directory / modules[0]
        elif (directory / modules[0] / "mod.rs").exists():
            current, directory = directory / modules[0] / "mod.rs", directory / modules[0]
        else:
            break
        modules = modules[1:]
    return str(current.relative_to(root)), modules


def retired_test_file(test, root=ROOT):
    return resolve_test(test, root)[0]


def check_retired(contract, read, root=ROOT):
    """Every retired test must be gone from the file that held it. The file and
    its inline test module must still exist, so a misspelled path cannot pass."""
    for entry in contract["retired_tests"]:
        path, modules = resolve_test(entry["test"], root)
        text = read(path)
        for module in modules:
            if not re.search(r"\bmod\s+" + re.escape(module) + r"\s*\{", text):
                raise ValueError(contract["name"] + ": retired test module " + module + " is not in " + path)
        name = entry["test"].rsplit("::", 1)[1]
        if re.search(r"\bfn\s+" + re.escape(name) + r"\s*[<(]", text):
            raise ValueError(contract["name"] + ": retired test still exists in " + path + ": " + entry["test"])


# --------------------------------------------------------------------- index

def index_text(contracts, read):
    rows = [
        "# Verified contracts",
        "",
        "Generated by `python3 scripts/ci/verify-runtime.py --write-index` from `proofs/*.json`;",
        "the proof run fails when this table is stale. Properties counts the top-level `ensures`",
        "clauses of the bound production functions. The method and its limits are described in",
        "[verified runtime transitions](verified-runtime.md); the IPAM search has its own runner",
        "([verified address allocation](verified-ipam.md)).",
        "",
        "| Contract | Production source | Summary | Properties | Mutants | Retired tests |",
        "| --- | --- | --- | ---: | ---: | ---: |",
    ]
    for name, contract in contracts.items():
        template = read(contract["template"])
        count = sum(properties(template, item) for item in contract["sources"])
        sources = "<br>".join("`%s`" % item["source"] for item in contract["sources"])
        summary = contract["summary"].replace("|", "\\|")
        rows.append("| `%s` | %s | %s | %d | %d | %d |" % (
            name, sources, summary, count, len(contract["mutants"]), len(contract["retired_tests"])))
    return "\n".join(rows) + "\n"


# ------------------------------------------------------------------ checking

def prepare(contract, read):
    """Static checks and every generated file of one contract (no prover)."""
    template = read(contract["template"])
    sources = {item["source"]: read(item["source"]) for item in contract["sources"]}
    annotations = {entry["file"]: read(entry["file"]) for entry in contract["annotations"]}
    check_witness(template, contract)
    texts = {contract["template"]: template}
    texts.update(annotations)
    for item in contract["sources"]:
        bound, body = executable(sources[item["source"]], item["signature"])
        texts[item["source"]] = bound + "\n" + body
    holes = trust_holes(texts)
    check_trusted(contract, holes)
    generated = render_contract(contract, sources, template, annotations)
    mutants = []
    for mutant in contract["mutants"]:
        original = sources[mutant["source"]]
        if original.count(mutant["before"]) != 1:
            raise ValueError("Mutation must identify one production expression: " + mutant["name"])
        changed = dict(sources, **{mutant["source"]: original.replace(mutant["before"], mutant["after"])})
        text = render_contract(contract, changed, template, annotations)
        if text == generated:
            raise ValueError("Mutation does not change the generated proof: " + mutant["name"])
        mutants.append((mutant["name"], text))
    return {
        "template": template, "sources": sources, "annotations": annotations,
        "generated": generated, "mutants": mutants, "holes": holes,
    }


def in_ci(environ=os.environ):
    value = environ.get("CI", "").strip().lower()
    return value not in ("", "0", "false", "no") or environ.get("GITHUB_ACTIONS") == "true"


def selection(only, contracts, environ=os.environ, shard=None):
    if shard is not None:
        # CI splits the contracts over parallel jobs: shard K of N takes every Nth
        # contract in name order, so the N shards together run each one exactly once.
        if only is not None:
            raise ValueError("--only and --shard do not combine")
        match = re.fullmatch(r"([1-9][0-9]*)/([1-9][0-9]*)", shard)
        if match is None or int(match[1]) > int(match[2]):
            raise ValueError("--shard takes K/N with 1 <= K <= N")
        return [name for index, name in enumerate(contracts) if index % int(match[2]) == int(match[1]) - 1]
    if only is None:
        return list(contracts)
    if in_ci(environ):
        raise ValueError("--only is for local work; CI runs every contract")
    names = [name for name in only.split(",") if name]
    unknown = [name for name in names if name not in contracts]
    if unknown or not names:
        raise ValueError("Unknown contract: " + ", ".join(unknown or [only]))
    return [name for name in contracts if name in names]


def attempt(tools, binary, pin, folder, label, text):
    path = folder / (label + ".rs")
    path.write_text(text)
    try:
        return tools.verify(binary, path, folder / label, pin)
    except Exception as error:  # timeouts and malformed output are failures, never rejections
        return error


def judge(tools, contract, prepared, outcomes):
    """Evaluate one contract's prover results in declaration order."""
    result = {"negative_controls": {}}
    production = outcomes["production"]
    if isinstance(production, Exception):
        result["error"] = "Production runtime proof failed: " + type(production).__name__ + ": " + str(production)
    else:
        rc, verified = production
        result["production"] = verified
        # A reply that leaves a key out (Verus stopped before the proof) is a failure, not a crash.
        if (rc or not verified.get("success", False) or verified.get("errors", 1)
                or not verified.get("is-verifying-entire-crate", False)):
            result["error"] = "Production runtime proof failed: " + contract["name"]
        elif verified.get("verified", 0) < contract["minimum_verified"]:
            result["error"] = "Expected the complete contract and its non-vacuity witnesses to be verified"
    for label, _ in prepared["mutants"]:
        outcome = outcomes[label]
        if isinstance(outcome, Exception):
            result["negative_controls"][label] = {"exception": type(outcome).__name__ + ": " + str(outcome)}
            rejected = False
        else:
            rc, verified = outcome
            result["negative_controls"][label] = verified
            rejected = tools.rejected_by_proof(rc, verified, contract["negative_diagnostics"])
        if not rejected:
            result.setdefault("error", "Broken production variant was not rejected by the prover: " + label)
    return result


def describe(tools, name, contract, ready, raw):
    sources = []
    for item in contract["sources"]:
        text = ready["sources"][item["source"]]
        bound, body = executable(text, item["signature"])
        entry = {
            "source": item["source"], "function": item["function"],
            "source_sha256": tools.sha256(text.encode()),
            "executable_body_sha256": tools.sha256(body.encode()),
        }
        if bound:
            entry["executable_items_sha256"] = tools.sha256(bound.encode())
        sources.append(entry)
    occurrences = {(pattern, origin): count for pattern, origin, count in ready["holes"]}
    return {
        "contract_file": "proofs/" + name + ".json",
        "contract_sha256": tools.sha256(raw),
        "summary": contract["summary"],
        "sources": sources,
        "template_sha256": tools.sha256(ready["template"].encode()),
        "annotation_sha256": {path: tools.sha256(text.encode()) for path, text in ready["annotations"].items()},
        "generated_sha256": tools.sha256(ready["generated"].encode()),
        "minimum_verified": contract["minimum_verified"],
        "trusted": [dict(entry, occurrences=occurrences[(entry["pattern"], entry["file"])])
                    for entry in contract["trusted"]],
        "retired_tests": contract["retired_tests"],
    }


def main(argv=None, environ=os.environ):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--only", help="comma-separated contracts (local work only; refused in CI)")
    parser.add_argument("--shard", metavar="K/N", help="verify every Nth contract, starting at the Kth")
    parser.add_argument("--jobs", type=int, default=min(os.cpu_count() or 1, 4))
    parser.add_argument("--list", action="store_true", help="list the contracts and exit")
    parser.add_argument("--write-index", action="store_true", help="refresh " + INDEX + " and exit")
    args = parser.parse_args(argv)
    contracts, _ = load_contracts()

    def read(path):
        return (ROOT / path).read_text()

    if args.list:
        for name, contract in contracts.items():
            print(name + "\t" + ",".join(item["source"] for item in contract["sources"]) + "\t" + contract["summary"])
        return
    if args.write_index:
        for contract in contracts.values():
            prepare(contract, read)
            check_retired(contract, read)
        (ROOT / INDEX).write_text(index_text(contracts, read))
        return
    if args.cache is None or args.output is None:
        parser.error("--cache and --output are required to run the proofs")
    if args.jobs < 1:
        parser.error("--jobs must be at least 1")
    chosen = selection(args.only, contracts, environ, args.shard)
    args.cache = args.cache.resolve()
    args.output = args.output.resolve()
    args.output.mkdir(parents=True, exist_ok=False)
    tools = support()
    paths = input_paths(contracts)
    checkout_before = tools.source_state(paths)
    pin = json.loads((ROOT / "scripts/ci/verus.json").read_text())
    record = {
        "schema": SCHEMA,
        "started_at": datetime.now(timezone.utc).isoformat(),
        **checkout_before,
        "verus": pin["version"], "verus_commit": pin["commit"],
        "no_cheating": True, "selection": "all" if args.only is None and args.shard is None else chosen,
        **({} if args.shard is None else {"shard": args.shard}), "jobs": args.jobs,
        "contracts": {}, "status": "running",
    }
    extracted = None
    try:
        cache = {}

        def snapshot(path):
            if path not in cache:
                cache[path] = (ROOT / path).read_text()
            return cache[path]

        reread, raw = load_contracts()
        if reread != contracts or set(input_paths(reread)) != paths:
            raise ValueError("Proof contracts changed while reading proof inputs")
        prepared = {name: prepare(contract, snapshot) for name, contract in contracts.items()}
        for contract in contracts.values():
            check_retired(contract, snapshot)
        # A local --only run leaves the table to the full run, so branches that each add a
        # contract do not all rewrite it. CI refuses --only, so CI always checks it.
        if args.only is None and snapshot(INDEX) != index_text(contracts, snapshot):
            raise ValueError("Run verify-runtime.py --write-index: " + INDEX + " is stale")
        for path in paths:
            snapshot(path)
        record["source_state_after_read"] = tools.source_state(paths)
        if record["source_state_after_read"] != checkout_before:
            raise ValueError("Checkout changed while reading proof inputs")
        extracted, binary, asset = tools.install_verus(args.cache, pin)
        record["verus_archive"] = asset
        for name in chosen:
            record["contracts"][name] = describe(tools, name, contracts[name], prepared[name], raw[name])
            (args.output / name).mkdir()
        # Every prover call is independent; results are assembled in contract
        # and declaration order, so the record does not depend on scheduling.
        work = [(name, label, text) for name in chosen
                for label, text in [("production", prepared[name]["generated"])] + prepared[name]["mutants"]]
        with ThreadPoolExecutor(max_workers=args.jobs) as pool:
            futures = [pool.submit(attempt, tools, binary, pin, args.output / name, label, text)
                       for name, label, text in work]
            outcomes = {}
            for (name, label, _), future in zip(work, futures):
                outcomes.setdefault(name, {})[label] = future.result()
        failure = None
        for name in chosen:
            result = record["contracts"][name]
            outcome = judge(tools, contracts[name], prepared[name], outcomes[name])
            if "production" in outcome:
                result["production"] = outcome["production"]
            result["negative_controls"] = outcome["negative_controls"]
            result["status"] = "failed" if "error" in outcome else "passed"
            if "error" in outcome:
                result["error"] = outcome["error"]
                failure = failure or ValueError(name + ": " + outcome["error"])
        if failure is not None:
            raise failure
        record["source_state_after_proof"] = tools.source_state(paths)
        if record["source_state_after_proof"] != checkout_before:
            raise ValueError("Checkout changed during proof verification")
        record["status"] = "passed"
    except BaseException as error:
        record["status"] = "failed"
        record["error"] = type(error).__name__ + ": " + str(error)
        raise
    finally:
        tools.finish_record(record, args.output, extracted)
    print(json.dumps(record, indent=2))


if __name__ == "__main__":
    try:
        main()
    except ValueError as error:
        print("verify-runtime: " + str(error), file=sys.stderr)
        sys.exit(1)
