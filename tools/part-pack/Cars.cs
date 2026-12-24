// Compares the game's cars with a character's own vehicle form, and pictures them. Reads the archives only.
using System.Text.Json;
using CodeWalker.GameFiles;
using SharpDX;

static class Cars
{
    // names: car models. out: a folder for <name>.json with the outline from the side and from above.
    public static void Compare(string game, string output, string[] names)
    {
        Directory.CreateDirectory(output);
        var rpfs = Survey.OpenGame(game);
        foreach (var name in names)
        {
            var e = rpfs.AllRpfs.SelectMany(r => r.AllEntries ?? new List<RpfEntry>()).OfType<RpfFileEntry>().Where(e => e.NameLower == name + "_hi.yft" || e.NameLower == name + ".yft").OrderBy(e => e.NameLower.Length).FirstOrDefault();
            if (e == null) { Console.WriteLine($"{name}: not in the game"); continue; }
            var y = rpfs.GetFile<YftFile>(e);
            var d = y.Fragment.Drawable;
            var bones = d.Skeleton?.Bones?.Items;
            var points = new List<float[]>();
            foreach (var m in d.DrawableModels.High)
                foreach (var g in m.Geometries)
                {
                    var v = g.VertexData;
                    var index = g.IndexBuffer.Indices;
                    var shader = g.Shader?.Name.ToString() ?? "";
                    for (int i = 0; i + 2 < index.Length; i += 3)
                    {
                        var row = new float[10];
                        for (int k = 0; k < 3; k++) { var p = v.GetVector3(index[i + k], 0); row[k * 3] = p.X; row[k * 3 + 1] = p.Y; row[k * 3 + 2] = p.Z; }
                        row[9] = shader.Contains("paint") ? 1 : shader.Contains("glass") ? 2 : shader.Contains("light") ? 3 : shader.Contains("tire") ? 4 : 0;
                        points.Add(row);
                    }
                }
            var wheels = bones?.Where(b => b.Name.StartsWith("wheel_")).Select(b => new { b.Name, at = new[] { b.AbsTransform.M41, b.AbsTransform.M42, b.AbsTransform.M43 } });
            File.WriteAllText(Path.Combine(output, name + ".json"), JsonSerializer.Serialize(new { name, triangles = points, wheels }));
            var min = d.BoundingBoxMin; var max = d.BoundingBoxMax;
            var shaders = d.ShaderGroup.Shaders.data_items.Select(s => $"{s.Name}[{string.Join(",", s.ParametersList.Parameters.Where(p => p.Data is TextureBase).Select(p => ((TextureBase)p.Data).Name))}]").Distinct();
            Console.WriteLine($"{name} ({e.Path}): {max.Y - min.Y:0.00} long, {max.X - min.X:0.00} wide, {max.Z - min.Z:0.00} high, {points.Count} triangles\n   {string.Join(" ", shaders)}");
        }
    }
}

// One of the game's cars taken apart: every corner with its bone (door, hood, wheel), every material with its textures.
sealed class GameCar
{
    public sealed class Group
    {
        public string Shader = "", Bone = "";
        public Dictionary<string, string> Maps = new();
        /// 0: its own colour. 1: the car's first paint, 2: its second, 4: the wheels', 6: the inside's, 7: the dashboard's.
        public int Paint;
        /// For a badge: the paint under it.
        public int Under;
        /// Its colour when it has its own.
        public Vector3 Tint = Vector3.One;
        public List<Vector3> P = new(), N = new();
        public List<Vector2> Uv = new();
        public List<Vector4> T = new();
        public List<int> Index = new();
    }
    public readonly List<Group> Groups = new();
    public readonly Dictionary<string, Texture> Textures = new();
    public readonly Dictionary<string, Matrix> Bones = new();
    /// The names of the textures that are in its own files.
    public readonly HashSet<string> Own = new();

    /// `near`: the finer model that GTA shows close by.
    public GameCar(RpfManager rpfs, string name, bool near = true)
    {
        var all = rpfs.AllRpfs.SelectMany(r => r.AllEntries ?? new List<RpfEntry>()).OfType<RpfFileEntry>().ToList();
        RpfFileEntry? Find(string file) => all.LastOrDefault(e => e.NameLower == file);
        var yft = rpfs.GetFile<YftFile>((near ? Find(name + "_hi.yft") : null) ?? Find(name + ".yft") ?? throw new Exception($"{name} is not in the game"));
        var f = yft.Fragment;
        foreach (var file in new[] { "vehshare.ytd", name + ".ytd", name + "+hi.ytd" })
            if (Find(file) is { } e)
                foreach (var t in rpfs.GetFile<YtdFile>(e)?.TextureDict?.Textures?.data_items ?? Array.Empty<Texture>()) { Textures[t.Name.ToLowerInvariant()] = t; if (file != "vehshare.ytd") Own.Add(t.Name.ToLowerInvariant()); }
        foreach (var t in f.Drawable.ShaderGroup.TextureDictionary?.Textures?.data_items ?? Array.Empty<Texture>()) Textures[t.Name.ToLowerInvariant()] = t;
        // The inside's picture is shared between cars: whichever dictionary has it.
        foreach (var e in all.Where(e => e.NameLower.StartsWith("vehicles_") && e.NameLower.EndsWith("interior.ytd")))
            foreach (var t in rpfs.GetFile<YtdFile>(e)?.TextureDict?.Textures?.data_items ?? Array.Empty<Texture>()) Textures.TryAdd(t.Name.ToLowerInvariant(), t);
        var bones = f.Drawable.Skeleton.Bones.Items;
        foreach (var b in bones) Bones[b.Name] = b.AbsTransform;
        Add(f.Drawable, bones, null);
        // Wheels are apart, once for the front and sometimes once for the back.
        var lod = f.PhysicsLODGroup?.PhysicsLOD1;
        var children = lod?.Children?.data_items ?? Array.Empty<FragPhysTypeChild>();
        foreach (var c in children)
        {
            var bone = bones.FirstOrDefault(b => b.Tag == c.BoneTag)?.Name ?? "";
            if (c.Drawable1?.DrawableModels?.High?.Any(m => m.Geometries?.Length > 0) == true) Add(c.Drawable1, bones, bone, f.Drawable.ShaderGroup);
        }
    }
    void Add(DrawableBase d, Bone[] bones, string? fixedBone, ShaderGroup? shaders = null)
    {
        foreach (var m in d.DrawableModels.High)
            foreach (var g in m.Geometries)
            {
                var s = g.Shader ?? (shaders ?? d.ShaderGroup)?.Shaders.data_items[g.ShaderID];
                var maps = new Dictionary<string, string>();
                int paint = 0; var tint = Vector3.One;
                if (s?.ParametersList != null)
                    foreach (var (h, p) in s.ParametersList.Hashes.Zip(s.ParametersList.Parameters))
                    {
                        if (p.Data is Vector4 v4 && (ShaderParamNames)(uint)h == ShaderParamNames.matDiffuseColor) (paint, tint) = v4.X == 2 ? ((int)v4.Y, Vector3.One) : (0, new Vector3(v4.X, v4.Y, v4.Z));
                        if (p.Data is TextureBase t) maps[((ShaderParamNames)(uint)h).ToString()] = t.Name?.ToLowerInvariant() ?? "";
                    }
                var v = g.VertexData;
                bool skin = (v.Info.Flags & 4) != 0;
                var byBone = new Dictionary<string, Group>();
                var index = g.IndexBuffer.Indices;
                var known = new Dictionary<(string, int), int>();
                for (int i = 0; i + 2 < index.Length; i += 3)
                {
                    string bone = fixedBone ?? "";
                    if (fixedBone == null)
                    {
                        int b = skin ? Heaviest(v, index[i], g.BoneIds) : m.BoneIndex;
                        bone = b >= 0 && b < bones.Length ? bones[b].Name : "";
                    }
                    if (!byBone.TryGetValue(bone, out var o)) { byBone[bone] = o = new Group { Shader = s?.Name.ToString() ?? "", Bone = bone, Maps = maps, Paint = paint, Tint = tint }; Groups.Add(o); }
                    for (int k = 0; k < 3; k++)
                    {
                        int at = index[i + k];
                        if (!known.TryGetValue((bone, at), out int n))
                        {
                            known[(bone, at)] = n = o.P.Count;
                            o.T.Add((v.Info.Flags >> 14 & 1) != 0 ? v.GetVector4(at, 14) : new Vector4());
                            o.P.Add(v.GetVector3(at, 0)); o.N.Add(v.GetVector3(at, 3)); o.Uv.Add((v.Info.Flags & 64) != 0 ? v.GetVector2(at, 6) : new Vector2());
                        }
                        o.Index.Add(n);
                    }
                }
            }
    }
    static int Heaviest(VertexData v, int at, ushort[]? ids)
    {
        var w = v.GetColour(at, 1); var b = v.GetColour(at, 2);
        var pairs = new[] { (w.R, b.R), (w.G, b.G), (w.B, b.B), (w.A, b.A) };
        int n = pairs.MaxBy(p => p.Item1).Item2;
        return ids != null && n < ids.Length ? ids[n] : n;
    }
    /// The whole of it for the project's own picture tools: every group with its bone, and the textures it uses.
    public void Picture(string file)
    {
        var used = Groups.SelectMany(g => g.Maps.Values).Concat(Own).Distinct().Where(Textures.ContainsKey).Select(n => (n, t: Textures[n])).Where(x => x.t.Format is TextureFormat.D3DFMT_DXT1 or TextureFormat.D3DFMT_DXT5 or TextureFormat.D3DFMT_A8);
        File.WriteAllText(file, JsonSerializer.Serialize(new
        {
            textures = used.ToDictionary(x => x.n, x => new { w = x.t.Width, h = x.t.Height, rgb = Convert.ToBase64String(global::Textures.Pixels(x.t)) }),
            groups = Groups.Select(g => new { bone = g.Bone, shader = g.Shader, paint = g.Paint, maps = g.Maps, p = g.P.SelectMany(v => new[] { v.X, v.Y, v.Z }), uv = g.Uv.SelectMany(v => new[] { v.X, v.Y }), i = g.Index }),
            bones = Bones.ToDictionary(b => b.Key, b => new[] { b.Value.M41, b.Value.M42, b.Value.M43 }),
        }));
    }
    public void Describe()
    {
        foreach (var g in Groups.GroupBy(g => (g.Bone, g.Shader + $" paint {g.Paint} tint {g.Tint.X:0.00} {g.Tint.Y:0.00} {g.Tint.Z:0.00}", string.Join(",", g.Maps.Select(m => $"{m.Key}={m.Value}")))))
        {
            var p = g.SelectMany(x => x.P).ToList();
            Vector3 lo = p.Aggregate(Vector3.Min), hi = p.Aggregate(Vector3.Max);
            Console.WriteLine($"{g.Key.Bone,-18} {g.Key.Item2,-26} {g.Sum(x => x.Index.Count) / 3,5} t  {lo.X:0.00} {lo.Y:0.00} {lo.Z:0.00} .. {hi.X:0.00} {hi.Y:0.00} {hi.Z:0.00}  {g.Key.Item3}");
        }
        foreach (var t in Groups.SelectMany(g => g.Maps.Values).Distinct().Order()) Console.WriteLine(Textures.TryGetValue(t, out var x) ? $"  {t}: {x.Width}x{x.Height} {x.Format} {x.Levels}" : $"  {t}: NOT FOUND");
        foreach (var t in Textures.Values.Where(t => !Groups.Any(g => g.Maps.ContainsValue(t.Name.ToLowerInvariant())) && Own.Contains(t.Name.ToLowerInvariant()))) Console.WriteLine($"  not used: {t.Name} {t.Width}x{t.Height} {t.Format}");
        foreach (var (n, m) in Bones.Where(b => b.Key.StartsWith("wheel") || b.Key.StartsWith("seat_d"))) Console.WriteLine($"  bone {n} {m.M41:0.000} {m.M42:0.000} {m.M43:0.000}");
    }
}
