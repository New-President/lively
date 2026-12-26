"""Convert upstream .resw without translating or normalizing resource keys, leave out the
texts of its donation page, and add the texts only this window has (own_texts.json).
LIVELY_ORIGINAL names a checkout of the branch old-lively.
"""
import json
import os
import re
from pathlib import Path
import xml.etree.ElementTree as ET

CRATE = Path(__file__).resolve().parents[1]
SOURCE = Path(os.environ["LIVELY_ORIGINAL"]) / "src/Lively/Lively.UI.WinUI/Strings"
LEFT_OUT = {"TextBecomePatreonMember.Content", "TextPatreonMembersThankYou.Text", "TitlePatreon.Text"}
OWN = json.loads(Path(__file__).with_name("own_texts.json").read_text(encoding="utf-8"))


# The app has its own name. These texts are about the original, its author and its file format.
ORIGINAL = {"AboutMe.Text", "Website.Description", "LivelyExceptionNotLivelyZip"}


def renamed(key, text):
    if key in ORIGINAL:
        return text
    text = re.sub(r"github\.com/rocksdanister/lively/relea\w+", "github.com/New-President/Rustly/releases", text)
    return re.sub(r"(?<![A-Za-z0-9/._-])[Ll]l?ively(?!\.zip)", "Rustly", text)


def catalogue(resource):
    """All texts of one culture, from its Resources.resw."""
    entries = {node.attrib["name"]: node.findtext("value", "")
               for node in ET.parse(resource).getroot().findall("data")}
    return {key: renamed(key, text) for key, text in entries.items() if key not in LEFT_OUT} | OWN[resource.parent.name]


if __name__ == "__main__":
    sources = sorted(SOURCE.glob("*/*.resw"))
    for resource in sources:
        target = CRATE / "resources" / (resource.parent.name + ".json")
        target.write_text(json.dumps(catalogue(resource), ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    print(f"Converted {len(sources)} cultures")
