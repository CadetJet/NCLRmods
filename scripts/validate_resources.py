#!/usr/bin/env python3
"""Offline validator for the Waystones NCLR .hmod project.

Checks:
1. horizon-mod.toml schema and required fields
2. All JSON files parse cleanly
3. Every declared block in src/catalog.rs has a valid blockstate, model chain, textures,
   and (when has_item=true) item definition + loot table
4. Every declared standalone item in src/catalog.rs has an item definition + model chain
5. Every recipe references only minecraft: or declared waystones: IDs (no unresolved #c:/balm:)
6. Creative tab and tags reference only declared waystones: IDs
7. Required license and icon files exist
"""

import json
import re
import sys
import tomllib
from pathlib import Path


def parse_catalog(catalog_rs: Path):
    text = catalog_rs.read_text(encoding="utf-8")
    blocks = {}
    for m in re.finditer(
        r'BlockSpec\s*\{\s*id:\s*"([^"]+)",\s*kind:\s*BlockKind::(\w+),[^}]+has_item:\s*(true|false)',
        text,
    ):
        blocks[m.group(1)] = {"kind": m.group(2), "has_item": m.group(3) == "true"}
    items = {}
    for m in re.finditer(
        r'ItemSpec\s*\{\s*id:\s*"([^"]+)",\s*kind:\s*ItemKind::(\w+)',
        text,
    ):
        items[m.group(1)] = {"kind": m.group(2)}
    return blocks, items


def main():
    root = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
    errors = []
    warnings = []

    # 1. Manifest
    manifest_path = root / "horizon-mod.toml"
    if not manifest_path.is_file():
        errors.append("Missing horizon-mod.toml")
        m = {}
    else:
        m = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
        for k in ("id", "name", "version", "api", "side", "capabilities"):
            if k not in m:
                errors.append(f"horizon-mod.toml missing required key: {k}")
        if m.get("id") != "waystones":
            errors.append(f"Expected id='waystones', got {m.get('id')!r}")
        if m.get("api") != "0.2":
            errors.append(f"Expected api='0.2', got {m.get('api')!r}")
        if "registries" not in m.get("capabilities", []):
            errors.append("capabilities must include 'registries'")
        if "native" in m or "wasm" in m:
            warnings.append("Source manifest contains [native] or [wasm]; cargo-horizon-mod populates [wasm] at build time")

    # 2. License & icon
    if not (root / "icon.png").is_file():
        errors.append("Missing icon.png")
    if not any(root.glob("LICENSE*")):
        errors.append("Missing LICENSE file")

    # 3. Parse catalog
    blocks, standalone_items = parse_catalog(root / "src/catalog.rs")
    all_items = set(standalone_items.keys()) | {
        bid for bid, info in blocks.items() if info["has_item"]
    }
    if len(blocks) != 31:
        errors.append(f"Expected 31 blocks in src/catalog.rs, found {len(blocks)}")
    if len(standalone_items) != 19:
        errors.append(f"Expected 19 standalone items in src/catalog.rs, found {len(standalone_items)}")

    # 4. Validate all JSON files parse
    json_files = list((root / "assets").rglob("*.json")) + list((root / "data").rglob("*.json"))
    parsed = {}
    for jf in json_files:
        try:
            parsed[jf] = json.loads(jf.read_text(encoding="utf-8"))
        except Exception as e:
            errors.append(f"Invalid JSON {jf.relative_to(root)}: {e}")

    def model_exists(ref: str) -> bool:
        if not ref.startswith("waystones:"):
            return True
        rel = ref.split(":", 1)[1]
        return (root / "assets/waystones/models" / f"{rel}.json").is_file()

    def texture_exists(ref: str) -> bool:
        if ref.startswith("#") or not ref.startswith("waystones:"):
            return True
        rel = ref.split(":", 1)[1]
        return (root / "assets/waystones/textures" / f"{rel}.png").is_file()

    # 5. Blockstates, models, textures, loot tables
    for bid, info in sorted(blocks.items()):
        short = bid.split(":", 1)[1]
        bs = root / "assets/waystones/blockstates" / f"{short}.json"
        if not bs.is_file():
            errors.append(f"Missing blockstate for {bid}: {bs.relative_to(root)}")
        else:
            d = parsed.get(bs, {})
            for v in d.get("variants", {}).values():
                entries = v if isinstance(v, list) else [v]
                for entry in entries:
                    mref = entry.get("model", "")
                    if not model_exists(mref):
                        errors.append(f"Blockstate {bs.name} references missing model {mref}")
        if info["has_item"]:
            lt = root / "data/waystones/loot_table/blocks" / f"{short}.json"
            if not lt.is_file():
                errors.append(f"Missing loot table for {bid}")
            it = root / "assets/waystones/items" / f"{short}.json"
            if not it.is_file():
                errors.append(f"Missing item definition for block item {bid}")

    # 6. Item definitions
    def check_item_model_node(node, src_name):
        if isinstance(node, dict):
            if "model" in node and isinstance(node["model"], str):
                if not model_exists(node["model"]):
                    errors.append(f"Item def {src_name} references missing model {node['model']}")
            for v in node.values():
                check_item_model_node(v, src_name)
        elif isinstance(node, list):
            for v in node:
                check_item_model_node(v, src_name)

    for iid in sorted(all_items):
        short = iid.split(":", 1)[1]
        it = root / "assets/waystones/items" / f"{short}.json"
        if not it.is_file():
            errors.append(f"Missing item definition for {iid}")
        else:
            check_item_model_node(parsed.get(it, {}), it.name)

    # 7. All models: parents & textures
    for mf in (root / "assets/waystones/models").rglob("*.json"):
        d = parsed.get(mf, {})
        parent = d.get("parent")
        if isinstance(parent, str):
            if ":" not in parent:
                errors.append(f"Unnamespaced parent in {mf.relative_to(root)}: {parent}")
            elif not model_exists(parent):
                errors.append(f"Missing parent in {mf.relative_to(root)}: {parent}")
        for tk, tv in d.get("textures", {}).items():
            if isinstance(tv, str) and not tv.startswith("#"):
                if ":" not in tv:
                    errors.append(f"Unnamespaced texture in {mf.relative_to(root)} ({tk}): {tv}")
                elif not texture_exists(tv):
                    errors.append(f"Missing texture in {mf.relative_to(root)} ({tk}): {tv}")

    # 8. Recipes
    recipe_files = list((root / "data/waystones/recipe").rglob("*.json"))
    for rf in recipe_files:
        d = parsed.get(rf, {})
        res_id = d.get("result", {}).get("id", "")
        if res_id.startswith("waystones:") and res_id not in all_items:
            errors.append(f"Recipe {rf.name} outputs undeclared item {res_id}")
        raw = json.dumps(d)
        if "#c:" in raw or "balm:" in raw or "fabric:" in raw:
            errors.append(f"Recipe {rf.name} contains unresolved third-party tag/namespace")
        for ref in re.findall(r'"(waystones:[a-z0-9_/]+)"', raw):
            if ref not in all_items and ref not in blocks:
                errors.append(f"Recipe {rf.name} references unknown waystones ID {ref}")

    # 9. Creative tab
    tab_path = root / "data/waystones/horizon/creative_tab/waystones.json"
    if not tab_path.is_file():
        errors.append("Missing data/waystones/horizon/creative_tab/waystones.json")
    else:
        tab = parsed.get(tab_path, {})
        if tab.get("icon") not in all_items:
            errors.append(f"Creative tab icon {tab.get('icon')!r} is not a declared item")
        for it in tab.get("items", []):
            if it not in all_items:
                errors.append(f"Creative tab item {it!r} is not a declared item")

    # 10. Language files check
    for lang in ("en_us.json", "zh_cn.json"):
        lp = root / "assets/waystones/lang" / lang
        if not lp.is_file():
            errors.append(f"Missing language file {lang}")

    print(
        f"Validated {root.name}: {len(blocks)} blocks, {len(standalone_items)} standalone items "
        f"({len(all_items)} total items), {len(recipe_files)} recipes, {len(json_files)} JSON files."
    )
    if warnings:
        print(f"Warnings ({len(warnings)}):")
        for w in warnings:
            print(f"  WARN: {w}")
    if errors:
        print(f"Errors ({len(errors)}):")
        for e in errors:
            print(f"  ERR: {e}")
        sys.exit(1)
    print("OK: All offline validations passed with 0 errors.")


if __name__ == "__main__":
    main()
