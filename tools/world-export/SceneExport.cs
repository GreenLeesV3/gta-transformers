using System.Security.Cryptography;
using System.Text.Json;
using CodeWalker.GameFiles;
using SharpDX;

sealed class SceneExport(GameFileCache cache, string output, Action<string> status)
{
    readonly List<object> assets = [];
    readonly Dictionary<uint,string?> drawableAssets = [];
    readonly List<object> failures = [];
    readonly JsonSerializerOptions json = new() {PropertyNamingPolicy=JsonNamingPolicy.CamelCase};
    string Asset(string id, string source, Bounds bounds)
    {
        string path=Path.Combine(output,"assets",id+".gcol");
        var result=CollisionAsset.Write(path,bounds);
        using var stream=File.OpenRead(path);
        assets.Add(new {id,source,file="assets/"+id+".gcol",sha256=Convert.ToHexString(SHA256.HashData(stream)),
            result.Leaves,result.Vertices,result.Polygons,result.Unsupported});
        return id;
    }
    string? DrawableAsset(Archetype arch)
    {
        if (drawableAssets.TryGetValue(arch.Hash,out var cached)) return cached;
        string? id=null;
        try {
            DrawableBase? drawable=null;
            string source="";
            if (arch.DrawableDict!=0 && cache.YddDict.TryGetValue(arch.DrawableDict,out var dictionary)) {
                var ydd=cache.RpfMan.GetFile<YddFile>(dictionary);
                if (ydd?.Dict?.TryGetValue(arch.Hash,out var d) == true) drawable=d;
                source=dictionary.Path;
            }
            if (drawable==null && cache.YdrDict.TryGetValue(arch.Hash,out var entry)) {
                drawable=cache.RpfMan.GetFile<YdrFile>(entry)?.Drawable; source=entry.Path;
            }
            // Fragments can break or move. Catalog them, but do not bake their
            // unbroken physics state into permanent world terrain.
            if (drawable is Drawable model && model.Bound!=null)
                id=Asset($"drawable-{(uint)arch.Hash:x8}",source,model.Bound);
        } catch(Exception e) {failures.Add(new {kind="drawable",hash=(uint)arch.Hash,error=e.Message});}
        drawableAssets.Add(arch.Hash,id);
        return id;
    }
    public void Run(IEnumerable<BoundsStoreItem> exterior)
    {
        Directory.CreateDirectory(Path.Combine(output,"assets"));
        var ybnAssets=new HashSet<uint>();
        int count=0;
        foreach(var pair in cache.YbnDict.OrderBy(p=>p.Key)) {
            try {
                var file=cache.RpfMan.GetFile<YbnFile>(pair.Value);
                if(file?.Bounds==null) throw new InvalidDataException("Empty collision resource");
                Asset($"ybn-{pair.Key:x8}",pair.Value.Path,file.Bounds); ybnAssets.Add(pair.Key);
            } catch(Exception e) {failures.Add(new {kind="ybn",hash=pair.Key,path=pair.Value.Path,error=e.Message});}
            if(++count%250==0) status($"Exported {count}/{cache.YbnDict.Count} bounds assets");
        }
        using var instances=new StreamWriter(Path.Combine(output,"instances.jsonl.partial"),false);
        int instanceCount=0;
        void Instance(object item) {instances.WriteLine(JsonSerializer.Serialize(item,json)); instanceCount++;}
        foreach(var b in exterior.OrderBy(b=>(uint)b.Name).GroupBy(b=>((uint)b.Name,b.Layer)).Select(g=>g.First())) {
            if(ybnAssets.Contains((uint)b.Name)) Instance(new {kind="exterior",asset=$"ybn-{(uint)b.Name:x8}",layer=b.Layer,
                transform=Matrix.Identity.ToArray(),min=new[]{b.Min.X,b.Min.Y,b.Min.Z},max=new[]{b.Max.X,b.Max.Y,b.Max.Z}});
        }
        count=0;
        foreach(var pair in cache.YmapDict.OrderBy(p=>p.Key)) {
            try {
                var map=cache.RpfMan.GetFile<YmapFile>(pair.Value);
                if(map==null) throw new InvalidDataException("Missing map resource");
                foreach(var entity in map.AllEntities ?? []) {
                    try {
                    var def=entity._CEntityDef;
                    if(def.lodLevel!=rage__eLodType.LODTYPES_DEPTH_HD && def.lodLevel!=rage__eLodType.LODTYPES_DEPTH_ORPHANHD) continue;
                    if((def.flags&4)!=0) continue;
                    var arch=cache.GetArchetype(def.archetypeName);
                    if(arch==null) {failures.Add(new {kind="archetype",hash=(uint)def.archetypeName,map=pair.Value.Path,
                        position=new[]{entity.Position.X,entity.Position.Y,entity.Position.Z}});continue;}
                    entity.SetArchetype(arch);
                    string? asset=entity.IsMlo ? (ybnAssets.Contains(arch.Hash)?$"ybn-{(uint)arch.Hash:x8}":null) : DrawableAsset(arch);
                    var transform=Matrix.Scaling(entity.Scale)*Matrix.RotationQuaternion(entity.Orientation)*Matrix.Translation(entity.Position);
                    var lo=new[]{entity.BBMin.X,entity.BBMin.Y,entity.BBMin.Z};
                    var hi=new[]{entity.BBMax.X,entity.BBMax.Y,entity.BBMax.Z};
                    if(transform.ToArray().Concat(lo).Concat(hi).Any(f=>!float.IsFinite(f)))
                        throw new InvalidDataException("Non-finite entity transform or bounds");
                    Instance(new {kind=entity.IsMlo?"interior":"object",asset,archetype=(uint)arch.Hash,flags=def.flags,
                        archetypeFlags=arch.BaseArchetypeDef.flags,map=pair.Value.Path,mapHash=pair.Key,
                        scripted=map.IsScripted,transform=transform.ToArray(),
                        min=lo,max=hi});
                    } catch(Exception e) {failures.Add(new {kind="entity",index=entity.Index,map=pair.Value.Path,error=e.Message});}
                }
            } catch(Exception e) {failures.Add(new {kind="ymap",hash=pair.Key,path=pair.Value.Path,error=e.Message});}
            if(++count%250==0) status($"Exported placements {count}/{cache.YmapDict.Count}");
        }
        instances.Dispose();
        File.Move(Path.Combine(output,"instances.jsonl.partial"),Path.Combine(output,"instances.jsonl"),true);
        File.WriteAllText(Path.Combine(output,"scene.json"),JsonSerializer.Serialize(new {schema=1,
            coordinates="GTA right-handed Z-up metres",assets,instances=instanceCount,failures,
            limitations=new[]{"Runtime map/IPL state is not established by archive content alone.",
                "Breakable/moving fragments and interior entity sets require live-state validation.",
                "A null object asset may be non-colliding or have fragment physics; it is not proof of empty space."}},json));
        status($"Export complete: {assets.Count} assets, {instanceCount} placements, {failures.Count} reported failures");
    }
}
