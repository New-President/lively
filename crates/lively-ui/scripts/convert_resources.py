"""Convert upstream .resw without translating or normalizing resource keys.
Run from any directory: python crates/lively-ui/scripts/convert_resources.py
"""
import json
from pathlib import Path
import xml.etree.ElementTree as ET

crate = Path(__file__).resolve().parents[1]
source = crate.parents[1] / "src/Lively/Lively.UI.WinUI/Strings"
for resource in sorted(source.glob("*/*.resw")):
    entries = {node.attrib["name"]: node.findtext("value", "")
               for node in ET.parse(resource).getroot().findall("data")}
    target = crate / "resources" / (resource.parent.name + ".json")
    target.write_text(json.dumps(entries, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
print(f"Converted {len(list(source.glob('*/*.resw')))} cultures")
