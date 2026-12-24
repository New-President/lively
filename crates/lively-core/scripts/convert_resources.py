"""Convert the upstream RESX strings that the programs around the core use. Python stdlib only."""
from pathlib import Path
import json
import re
import xml.etree.ElementTree as ET
crate=Path(__file__).resolve().parents[1]
source=crate.parents[1]/'src/Lively/Lively/Properties'
destination=crate/'resources'
destination.mkdir(exist_ok=True)
# The interface has its own, complete files; the core would only carry the rest along.
code='\n'.join(path.read_text(encoding='utf-8') for path in crate.parent.glob('*/src/**/*.rs') if 'lively-ui' not in path.parts)
used=set(re.findall(r'"([^"\\\n]+)"',code))
for path in sorted(source.glob('Resources*.resx')):
    culture=path.stem.removeprefix('Resources').lstrip('.') or 'en-US'
    strings={node.attrib['name']: node.findtext('value', '') for node in ET.parse(path).getroot().findall('data') if node.attrib['name'] in used and 'type' not in node.attrib and 'mimetype' not in node.attrib}
    (destination/f'{culture}.json').write_text(json.dumps(strings,ensure_ascii=False,indent=2)+'\n', encoding='utf-8')
arms=[]
neutral={}
for path in sorted(destination.glob('*.json')):
    arms.append(f'"{path.stem}" => include_bytes!("../resources/{path.name}").as_slice(),')
    neutral.setdefault(path.stem.split('-')[0],path.name)
fallback='match language.split(\'-\').next().unwrap_or_default() {\n'+'\n'.join(f'"{code}" => include_bytes!("../resources/{name}").as_slice(),' for code,name in neutral.items())+'\n_ => include_bytes!("../resources/en-US.json").as_slice(),\n}'
(crate/'src/resources_generated.rs').write_text('pub fn embedded(language: &str) -> &\'static [u8] { match language {\n'+'\n'.join(arms)+'\n_ => '+fallback+',\n} }\n')
