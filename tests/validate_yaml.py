#!/usr/bin/env python3
"""Parse workflow and Calamares YAML and check browser/netinstall contracts."""
from pathlib import Path
import sys

import yaml

ROOT = Path(__file__).resolve().parent.parent
REQUIRED_BROWSERS = {"brave", "brave-origin", "chrome", "firefox", "zen"}


def load(path: Path):
    try:
        return yaml.safe_load(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeError, yaml.YAMLError) as exc:
        raise ValueError(f"{path.relative_to(ROOT)}: {exc}") from exc


def main() -> int:
    files = sorted((ROOT / ".github/workflows").glob("*.yml"))
    files += sorted((ROOT / "scripts/calamares").rglob("*.yaml"))
    files += sorted((ROOT / "scripts/calamares").rglob("*.yml"))
    files += sorted((ROOT / "scripts/calamares").rglob("*.conf"))
    if not files:
        print("No workflow or Calamares YAML files found", file=sys.stderr)
        return 1

    parsed = {}
    for path in files:
        value = load(path)
        if not isinstance(value, (dict, list)):
            raise ValueError(f"{path.relative_to(ROOT)}: expected a mapping or list")
        parsed[path.relative_to(ROOT).as_posix()] = value

    groups_path = "scripts/calamares/modules/netinstall-groups.yaml"
    groups = parsed.get(groups_path)
    if not isinstance(groups, list):
        raise ValueError(f"{groups_path}: expected a list of netinstall groups")
    for group in groups:
        if not isinstance(group, dict) or not isinstance(group.get("name"), str):
            raise ValueError(f"{groups_path}: each group must have a text name")
        for item in group.get("packages", []):
            if not isinstance(item, str) or not item.strip():
                raise ValueError(f"{groups_path}: package entries must be non-empty strings")
        for subgroup in group.get("subgroups", []):
            if not isinstance(subgroup, dict) or not isinstance(subgroup.get("name"), str):
                raise ValueError(f"{groups_path}: each subgroup must have a text name")
            for item in subgroup.get("packages", []):
                if not isinstance(item, str) or not item.strip():
                    raise ValueError(f"{groups_path}: subgroup package entries must be non-empty strings")

    chooser_path = "scripts/calamares/modules/packagechooser-browser.conf"
    chooser = parsed.get(chooser_path)
    if not isinstance(chooser, dict):
        raise ValueError(f"{chooser_path}: missing or invalid packagechooser config")
    if chooser.get("default") != "brave":
        raise ValueError(f"{chooser_path}: default browser must be 'brave'")
    items = chooser.get("items")
    if not isinstance(items, list):
        raise ValueError(f"{chooser_path}: items must be a list")
    item_ids = {item.get("id") for item in items if isinstance(item, dict)}
    missing_browsers = sorted(REQUIRED_BROWSERS - item_ids)
    if missing_browsers:
        raise ValueError(f"{chooser_path}: missing browser options: {', '.join(missing_browsers)}")

    ctx_path = "scripts/calamares/modules/contextualprocess-browser.conf"
    ctx = parsed.get(ctx_path)
    if not isinstance(ctx, dict) or not isinstance(ctx.get("packagechooser_browser"), dict):
        raise ValueError(f"{ctx_path}: missing packagechooser_browser mapping")
    ctx_keys = set(ctx["packagechooser_browser"].keys())
    missing_ctx = sorted((REQUIRED_BROWSERS | {"*"}) - ctx_keys)
    if missing_ctx:
        raise ValueError(f"{ctx_path}: missing contextualprocess mappings: {', '.join(missing_ctx)}")

    netinstall = parsed.get("scripts/calamares/modules/netinstall.conf")
    if not isinstance(netinstall, dict) or netinstall.get("required") is not False:
        raise ValueError("netinstall.conf must keep netinstall optional for offline installation")
    expected_url = "file:///etc/calamares/modules/netinstall-groups.yaml"
    if netinstall.get("groupsUrl") != expected_url:
        raise ValueError("netinstall.conf groupsUrl must point at the packaged group file")

    print(
        f"YAML validation passed ({len(files)} files; 5-browser packagechooser, "
        "contextualprocess, and offline netinstall checked)."
    )
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except ValueError as exc:
        print(f"::error title=YAML validation failed::{exc}", file=sys.stderr)
        raise SystemExit(1)
