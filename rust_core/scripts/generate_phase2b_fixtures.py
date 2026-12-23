"""Regenerate oracle fixtures from the original Tools tree, no third-party packages."""
import ast
import copy
import json
import subprocess
import sys
from pathlib import Path

root = Path(sys.argv[1]).resolve()
out = Path(__file__).resolve().parents[1] / "tests" / "fixtures" / "phase2b_baseline.json"
sys.path.insert(0, str(root))
from engines.motion import core, presets
from engines.quest import quest_core
from server import extra_masters

def literal(path, name):
    tree = ast.parse(path.read_text(encoding="utf-8"))
    return next(ast.literal_eval(n.value) for n in tree.body if isinstance(n, ast.Assign)
                and any(isinstance(t, ast.Name) and t.id == name for t in n.targets))

descriptions = literal(root / "tests/test_master_gs_description_port.py", "FIXTURES")
descriptions["ability"] = literal(root / "tests/test_passive_gas_description_port.py", "EXAMPLES")
cases = []
for kind, texts in descriptions.items():
    schema = extra_masters.metadata(kind)
    for text in texts:
        row = [""] * len(schema["columns"])
        row[2] = text
        cases.append({"kind": kind, "description": text, "row": row, "schema": schema})
# Include a real custom literal/token rule, prior to built-in classification.
custom = {"phrase":"追加効果[{power}]","values":{"Effect":"SELF_BUFF_ATK","Condition":"ALWAYS","EffectLevel":"{power}"},"level_kind":"strength"}
schema = extra_masters.metadata("ability")
schema["dictionary_rules"] = [custom]
cases.append({"kind":"ability","description":"追加効果［大］","row":[""]*7,"schema":schema})
js = """
const fs=require('node:fs'),vm=require('node:vm');
const ctx=vm.createContext({});
vm.runInContext(fs.readFileSync(process.argv[1],'utf8'),ctx);
ctx.cases=JSON.parse(fs.readFileSync(0,'utf8'));
console.log(vm.runInContext('JSON.stringify(cases.map(c=>MasterDescriptionParser.analyze(c.kind,c.description,c.row,c.schema)))',ctx));
"""
parser = root / "tests/fixtures/master_description_parser.js"
if not parser.is_file():
    parser = root / "web/master_description_parser.js"
results = json.loads(subprocess.run(["node","-e",js,str(parser)], input=json.dumps(cases,ensure_ascii=False), text=True,capture_output=True,check=True).stdout)
for case, result in zip(cases, results):
    case["expected"] = result
# Deterministic injected identifiers for Python and Rust.
ids = iter([f"stage_{i}" for i in range(1,7)])
presets.uid = lambda _: next(ids)
project = core.new_project()
initial = copy.deepcopy(project)
presets.activate_preview(project,"normal_attack")
activated = copy.deepcopy(project)
project["sequences"][0]["action"]="custom_sequence"
project["sequences"][0]["approved"]=True
presets.commit_preview(project)
committed=copy.deepcopy(project)
# Build an explicit custom stage edit from the legacy engine.
core.reorder_stage(project, project["sequences"][0]["id"], 0, 2)
reordered=copy.deepcopy(project)
# Decimal canonicalization and f32 validation derived from exact input bytes.
raw=(root/"tests/fixtures/quest/101.json").read_bytes()
doc=quest_core.parse_json_bytes(raw)
from decimal import Decimal
doc["enemy_status"][next(iter(doc["enemy_status"]))]["hp"]=Decimal("12.345678901234567890123456789")
encoded=quest_core.serialize_quest(doc).decode()
fixture={"descriptions":cases,"motion":{"initial":initial,"activated":activated,"before_commit":{**activated,"sequences":copy.deepcopy(committed["sequences"])},"committed":committed,"reordered":reordered},"decimal":{"document":encoded,"serialized":encoded}}
# The browser statistic function is pure. Evaluate it directly in a local vm.
stats_js=(root/"web/character_master_editor.js").read_text(encoding="utf-8")
start=stats_js.index(" function asStatInteger")
end=stats_js.index(" // Display one metric",start)
prefix=stats_js[stats_js.index(" const COLS="):stats_js.index(" let rows=")]
stats_source=prefix+stats_js[start:end]
def row(bp,hp,a,d,s): return [1000,0,bp,hp,a,d,s,0,0,0,0,0,0,0]
rows=[row(9,499,30,80,30),row(9,100,10,20,0),row(99,777,50,40,7),row(9,1000,100,120,32),row(9,301,20,40,1),row(0,555,60,70,10),row(9,"",4,5,2),row(9,5,4,5,33)]
result=json.loads(subprocess.run(["node","-e",stats_source+"\nconsole.log(JSON.stringify(calculateStatistics("+json.dumps(rows)+")));"],text=True,capture_output=True,check=True).stdout)
fixture["statistics"]={"rows":rows,"expected":result}
out.write_text(json.dumps(fixture,ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
print(f"{len(cases)} description cases, 4 motion states, decimal and BP statistics -> {out.name}")

# Public plan, revision and generation presets: invoke original server logic with
# synthetic files inside the fixture generation directory, not authoring data.
import tempfile
from server import character_master, formation_csv, public_data, quest_random, quest_random_presets, quest_index
from server.master_paths import default_master_path
with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
    base=Path(tmp)
    def put(path, content):
        p=base/path
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(content)
    masters={
        "skill":[["1","技","説明","ENEMY_ONE_ATTACK","","1","0","0"]],
        "ability":[["1","能力","説明","SELF_BUFF_ATK","ALWAYS","1",""]],
        "tactics":[["1","作戦","説明","100","PARTY_ALL","","0","BUFF_ATK","1","0"]],
        "offline_item":[[str(i),name,"説明"] for i,name in extra_masters.OFFLINE_ITEM_NAMES.items()],
    }
    for kind,rows in masters.items(): put(default_master_path(kind), extra_masters.csv_bytes(kind,rows))
    put(default_master_path("character"),character_master.csv_bytes([[1001,0,1,100,10,10,1,1,0,1,0,0,0,0]]))
    prev=json.loads((out.parent/"python_baseline.json").read_text(encoding="utf-8"))
    put("out/assets/data/formation/formation.csv",prev["formation"]["input"].encode())
    for i in [1000,2000,3000]: put(f"assets/image/character/sprite/mini_{i}_l.ExportJson",b"{}")
    put("assets/image/fixture.PNG",b"fixture dictionary data")
    cfg=prev["quest_random"]["config"]
    preview=quest_random.preview(base,cfg)
    fixture["preview"]={"config":cfg,"enemy_ids":[1000,2000,3000],"skill_ids":[1],"items":{str(i):name for i,name in extra_masters.OFFLINE_ITEM_NAMES.items()},"expected":preview}
    conditions={k:v for k,v in cfg.items() if k not in ("seed","quest_count")}
    request={"action":"add","name":"標準","expected_sha256":None,"conditions":conditions}
    result=quest_random_presets.change(base,request)
    content=(base/quest_random_presets.FILE).read_text(encoding="utf-8")
    fixture["presets"]={"request":request,"expected_content":content,"expected_sha256":result["sha256"]}
    put("out/quest/1.json",quest_core.serialize_quest(quest_core.parse_json_bytes(quest_core.serialize_quest(preview["document"]))))
    all_outputs=public_data.collect(base,include_quests=True,include_dictionaries=True)
    input_bytes={p.relative_to(base).as_posix():list(p.read_bytes()) for p in base.rglob("*") if p.is_file() and p.relative_to(base).as_posix().startswith(("out/data/","out/quest/"))}
    from hashlib import sha256
    assets=[{"path":p.relative_to(base/"assets").as_posix(),"sha256":sha256(p.read_bytes()).hexdigest()} for p in sorted((base/"assets").rglob("*")) if p.is_file()]
    fixture["public"]={"input_bytes":input_bytes,"assets":assets,"outputs":{key:list(val) for key,val in all_outputs.items()}}
    fixture["index"]=quest_index.quest_index(base)
out.write_text(json.dumps(fixture,ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
print("Additional original Python oracles: Quest preset, preview, index, public data/manifest.")
