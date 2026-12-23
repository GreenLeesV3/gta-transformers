// How the game's own props use a shader: parameters, sampler bytes and texture hints. Reads the archives only.
using System.Diagnostics;
using CodeWalker.GameFiles;

static class Survey
{
    public static RpfManager OpenGame(string game)
    {
        GTA5Keys.LoadFromPath(game, true);
        var rpfs = new RpfManager();
        rpfs.Init(game, true, _ => { }, e => Console.Error.WriteLine(e));
        return rpfs;
    }

    public static void Shaders(string game, string[] names, string output)
    {
        Directory.CreateDirectory(output);
        var rpfs = OpenGame(game);
        var wanted = names.ToDictionary(n => JenkHash.GenHash(n), n => n);
        var clock = Stopwatch.StartNew();
        var layouts = new Dictionary<string, int>();
        var usage = new Dictionary<string, int>();
        var example = new Dictionary<string, (RpfFileEntry Entry, int Shaders)>();
        int files = 0;
        foreach (var e in rpfs.AllRpfs.SelectMany(r => r.AllEntries ?? new List<RpfEntry>()).OfType<RpfFileEntry>()
            .Where(e => e.NameLower.EndsWith(".ydr") && e.NameLower.StartsWith("prop_") && e.GetFileSize() < 200_000))
        {
            if (clock.Elapsed.TotalSeconds > 45) break;
            YdrFile? y;
            try { y = rpfs.GetFile<YdrFile>(e); } catch { continue; }
            files++;
            var shaders = y?.Drawable?.ShaderGroup?.Shaders?.data_items;
            if (shaders == null) continue;
            foreach (var t in y!.Drawable.ShaderGroup.TextureDictionary?.Textures?.data_items ?? Array.Empty<Texture>())
            {
                var kind = t.Name.EndsWith("_n") ? "normal" : t.Name.EndsWith("_s") ? "specular" : "other";
                var u = $"{kind}: {t.G9_Format} usage {t.G9_UsageData:x} b23 {t.G9_Unknown_23h:x}";
                usage[u] = usage.GetValueOrDefault(u) + 1;
            }
            Tangents(y);
            foreach (var s in shaders)
            {
                if (!wanted.TryGetValue((uint)s.Name, out var name)) continue;
                var p = s.ParametersList;
                var values = string.Join(" ", p.Hashes.Zip(p.Parameters, (h, v) => $"{(ShaderParamNames)(uint)h}:{(v.DataType == 0 ? "T" : v.Data?.ToString())}"));
                var key = $"{name} file {s.FileName} bucket {s.RenderBucket} samplers [{string.Join(",", p.G9_Samplers ?? Array.Empty<byte>())}] info {p.G9_ParamInfos?.Unknown1}";
                layouts[key] = layouts.GetValueOrDefault(key) + 1;
                if (!example.ContainsKey(name) || shaders.Length < example[name].Shaders) example[name] = (e, shaders.Length);
                for (int i = 0; i < p.Parameters.Length; i++)
                    if (p.Parameters[i].Data is Texture t)
                    {
                        var u = $"{name} {(ShaderParamNames)(uint)p.Hashes[i]}: {t.G9_Format} usage {t.G9_UsageData:x} b23 {t.G9_Unknown_23h:x}";
                        usage[u] = usage.GetValueOrDefault(u) + 1;
                    }
            }
        }
        Console.WriteLine($"{files} props; cross(normal, tangent) * w points along +v {along}, against it {against}");
        foreach (var (k, n) in layouts.OrderByDescending(x => x.Value).Take(16)) Console.WriteLine($"{n,5} {k}");
        foreach (var (k, n) in usage.OrderByDescending(x => x.Value).Take(24)) Console.WriteLine($"{n,5} {k}");
        foreach (var (name, x) in example)
        {
            var y = rpfs.GetFile<YdrFile>(x.Entry);
            var xml = YdrXml.GetXml(y, output);
            File.WriteAllText(Path.Combine(output, name + ".xml"), xml);
            Console.WriteLine($"{name}: {x.Entry.Path}");
        }
    }

    // The list of add-on packs as the game has it.
    public static void DlcList(string game, string output)
    {
        var e = OpenGame(game).AllRpfs.SelectMany(r => r.AllEntries ?? new List<RpfEntry>()).OfType<RpfFileEntry>()
            .Single(e => e.Path.Equals(@"update\update.rpf\common\data\dlclist.xml", StringComparison.OrdinalIgnoreCase));
        Directory.CreateDirectory(Path.GetDirectoryName(output)!);
        File.WriteAllBytes(output, e.File.ExtractFile(e));
        Console.WriteLine($"{e.Path} -> {output}");
    }

    static int along, against;
    // Which way the game's own tangents turn, from its models' corners and texture coordinates.
    static void Tangents(YdrFile y)
    {
        foreach (var g in y.Drawable.DrawableModels?.High?.SelectMany(m => m.Geometries ?? Array.Empty<DrawableGeometry>()) ?? Array.Empty<DrawableGeometry>())
        {
            var v = g.VertexData;
            if (v?.Info == null || ((v.Info.Flags >> 14) & 1) == 0 || (v.Info.Flags & 0x49) != 0x49 || v.Info.Types != VertexDeclarationTypes.GTAV1) continue;
            var index = g.IndexBuffer.Indices;
            for (int i = 0; i + 2 < index.Length && i < 300; i += 3)
            {
                var p = new SharpDX.Vector3[3]; var uv = new SharpDX.Vector2[3];
                for (int k = 0; k < 3; k++) { p[k] = v.GetVector3(index[i + k], 0); uv[k] = v.GetVector2(index[i + k], 6); }
                var n = v.GetVector3(index[i], 3); var t = v.GetVector4(index[i], 14);
                SharpDX.Vector3 e1 = p[1] - p[0], e2 = p[2] - p[0]; SharpDX.Vector2 d1 = uv[1] - uv[0], d2 = uv[2] - uv[0];
                float det = d1.X * d2.Y - d2.X * d1.Y;
                if (MathF.Abs(det) < 1e-6f) continue;
                var dv = (e2 * d1.X - e1 * d2.X) / det;
                var b = SharpDX.Vector3.Cross(n, ToVector(t)) * t.W;
                float s = SharpDX.Vector3.Dot(b, dv);
                if (s > 0) along++; else if (s < 0) against++;
            }
        }
    }
    static SharpDX.Vector3 ToVector(SharpDX.Vector4 v) => new(v.X, v.Y, v.Z);
}
