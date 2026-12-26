"""Convert the upstream RESX strings that the programs around the core use. Python stdlib only.
LIVELY_ORIGINAL names a checkout of the branch old-lively."""
from pathlib import Path
import json
import os
import re
import sys
import xml.etree.ElementTree as ET
crate=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(crate.parent/'lively-ui/scripts'))
from convert_resources import renamed
source=Path(os.environ['LIVELY_ORIGINAL'])/'src/Lively/Lively/Properties'
destination=crate/'resources'
destination.mkdir(exist_ok=True)
# The interface has its own, complete files; the core would only carry the rest along.
code='\n'.join(path.read_text(encoding='utf-8') for path in crate.parent.glob('*/src/**/*.rs') if 'lively-ui' not in path.parts)
used=set(re.findall(r'"([^"\\\n]+)"',code))
for path in sorted(source.glob('Resources*.resx')):
    culture=path.stem.removeprefix('Resources').lstrip('.') or 'en-US'
    strings={node.attrib['name']: renamed(node.attrib['name'],node.findtext('value', '')) for node in ET.parse(path).getroot().findall('data') if node.attrib['name'] in used and 'type' not in node.attrib and 'mimetype' not in node.attrib}
    (destination/f'{culture}.json').write_text(json.dumps(strings,ensure_ascii=False,indent=2)+'\n', encoding='utf-8')
