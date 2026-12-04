import json, io, pathlib, cairosvg
from PIL import Image
root=pathlib.Path(".")
data=json.loads((root/".spark-batch.json").read_text())
aggpath=root/"Spark-Repositories.json"
aggregate=json.loads(aggpath.read_text())
assert aggregate["schemaVersion"]==1 and aggregate["kind"]=="spark-repositories"
assert len(aggregate["repositories"])==3
for entry in data["entries"]:
    folder=root/entry["path"]
    art=folder/"artwork"
    art.mkdir(parents=True,exist_ok=False)
    manifest=entry["manifest"]
    assert len(manifest["packages"])==1
    for name,size in [("icon",(256,256)),("tile",(600,200))]:
        raw=cairosvg.svg2png(bytestring=entry[name].encode(),output_width=size[0]*4,output_height=size[1]*4)
        img=Image.open(io.BytesIO(raw)).convert("RGBA").resize(size,Image.Resampling.LANCZOS)
        assert img.size==size
        if name=="icon":
            assert img.getpixel((0,0))[3]==0 and img.getchannel("A").getextrema()==(0,255)
        else:
            assert img.getchannel("A").getextrema()==(255,255)
            img=img.convert("RGB")
        img.save(art/(name+".png"),format="PNG",optimize=True)
        with Image.open(art/(name+".png")) as check:
            assert check.size==size
            check.verify()
    (folder/"Spark-Manifest.json").write_text(json.dumps(manifest,indent=2,ensure_ascii=False)+"\n")
    aggregate["repositories"].append(manifest)
    print(entry["path"],len(manifest["distribution"]),"mappings, verified PNGs")
assert len(aggregate["repositories"])==10
assert len({x["repository"].lower() for x in aggregate["repositories"]})==10
for m in aggregate["repositories"]:
    p=root/"Repositories"/m["repository"].split("github.com/")[1]/"Spark-Manifest.json"
    assert json.loads(p.read_text())==m
    assert len({d["assetPattern"] for d in m["distribution"]})==len(m["distribution"])
aggpath.write_text(json.dumps(aggregate,indent=2,ensure_ascii=False)+"\n")
with open("README.md","a") as f: f.write(data["notes"])
print("Verified ten manifest pairs, all seven new artwork pairs.")
