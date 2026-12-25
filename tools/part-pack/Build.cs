// The pack: rigid gen9 models, one texture dictionary per character, one archetype file, in an unencrypted dlc.rpf.
// The recipe (pack type, change sets, archetype flags, empty collision box, stock header fields) comes from the
// author's own skateboard pack in gta-skate-bridge, where it was worked out and seen working in the game.
using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Xml;
using CodeWalker.GameFiles;

static class Build
{
    public const string Pack = "tfparts";
    /// As the plugin writes it on GTA's car (car.rs).
    const string Plate = "BMBL BEE";
    static readonly CultureInfo Inv = CultureInfo.InvariantCulture;
    static string F(float v) => v.ToString("R", Inv);
    static float[] Sub(float[] a, float[] b) => new[] { a[0] - b[0], a[1] - b[1], a[2] - b[2] };
    static float Dot(float[] a, float[] b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

    sealed record Model(string Name, string Dictionary, byte[] Data, float[] Min, float[] Max);

    /// GTA's vehicle for a character, and its two paints.
    public sealed record Look(string Model, byte[] Paint, byte[] Stripes);

    // exports: folders written by tf-export, one per character. dlclist: the game's own, extracted.
    // looks: GTA's vehicle for each of them, put on him as kits/<character>.json says; read from the game's archives.
    public static void Run(string output, string dlclist, string[] exports, string? game, Dictionary<string, Look> looks, string kits)
    {
        var archives = game == null || looks.Count == 0 ? null : Survey.OpenGame(game);
        var cars = new SortedDictionary<string, object>();
        var effects = new SortedDictionary<string, object>();
        RpfManager.IsGen9 = true;
        var models = new Dictionary<string, Model>();
        var dictionaries = new List<(string Name, byte[] Data)>();
        var manifest = new SortedDictionary<string, object>();
        foreach (var folder in exports)
        {
            using var doc = JsonDocument.Parse(File.ReadAllBytes(Path.Combine(folder, "parts.json")));
            var root = doc.RootElement;
            var character = root.GetProperty("character").GetString()!;
            var dictionary = "tfp_" + character.ToLowerInvariant();
            var look = archives == null ? null : looks.GetValueOrDefault(character);
            var recipe = Path.Combine(kits, character + ".json");
            if (!File.Exists(recipe)) look = null;
            using var known = look == null ? null : JsonDocument.Parse(File.ReadAllBytes(recipe));
            var painted = known?.RootElement.TryGetProperty("painted", out var w) == true ? w.EnumerateArray().Select(v => v.GetSingle()).ToArray() : null;
            var textures = new Textures(folder, root.GetProperty("textures"), look?.Paint, look?.Stripes, painted);
            var parts = root.GetProperty("parts").EnumerateArray().Select(Read).ToList();
            var mine = new List<object>();
            if (look != null)
            {
                var kit = new Kit(new GameCar(archives!, look.Model), new GameCar(archives!, look.Model, false), Plate, parts, Path.Combine(folder, "poses.json"), recipe, textures);
                if (Environment.GetEnvironmentVariable("KIT_SURVEY") is { } panels) { kit.Survey(panels.Split(' ')); return; }
                var before = parts.Select(p => p.Name).ToList();
                kit.Run();
                var gone = before.Except(parts.Select(p => p.Name)).ToList();
                var (paint, stripes) = (look.Paint.Select(b => (int)b), look.Stripes.Select(b => (int)b));
                cars[character] = kit.Flies ? new { model = look.Model, flies = true, forward = kit.Forward, up = kit.Up, paint, stripes, gone, rotor = kit.Rotor } : new { model = look.Model, forward = kit.Forward, paint, stripes, gone };
            }
            foreach (var p in parts) foreach (var g in p.Geos) g.Shader = g.Look == null ? textures.Shader(p.Source) : textures.Shader(g.Look);
            if (Environment.GetEnvironmentVariable("KIT_PREVIEW") != null) Preview(Path.Combine(folder, "preview.json"), parts, textures);
            var built = parts.Where(p => !models.ContainsKey(p.Name)).ToList();
            foreach (var m in built.AsParallel().AsOrdered().WithDegreeOfParallelism(4).Select(b => MakeModel(b, dictionary))) models[m.Name] = m;
            foreach (var p in parts) mine.Add(new { name = p.Name, count = p.Count });
            dictionaries.Add((dictionary, textures.Dictionary()));
            manifest[character] = mine;
            Console.WriteLine($"{character}: {parts.Count} models, {built.Count} new, textures {dictionaries[^1].Data.Length / 1024} KB ({textures.Count})");
            if (root.TryGetProperty("effects", out var list) && list.EnumerateObject().Any())
            {
                var pictures = Textures.Effects(folder, list);
                var name = "tfx_" + character.ToLowerInvariant();
                dictionaries.Add((name, pictures.Dictionary()));
                effects[character] = new { dictionary = name, pictures = list.EnumerateObject().Select(e => e.Name).ToList() };
                Console.WriteLine($"{character}: {pictures.Count} effect textures, {dictionaries[^1].Data.Length / 1024} KB");
            }
        }
        if (cars.Count > 0) manifest["cars"] = cars;
        if (effects.Count > 0) manifest["effects"] = effects;
        var ytyp = XmlMeta.GetData(Xml(YtypXml(models.Values)), MetaFormat.RSC, "");
        var check = new YtypFile();
        check.Load(ytyp);
        if (check.AllArchetypes?.Length != models.Count) throw new Exception("The archetype file lost entries");

        var packDir = Path.Combine(output, "mods", "update", "x64", "dlcpacks", Pack);
        Directory.CreateDirectory(packDir);
        var path = Path.Combine(packDir, "dlc.rpf");
        if (File.Exists(path)) File.Delete(path);
        var dlc = RpfFile.CreateNew(packDir, "dlc.rpf", RpfEncryption.OPEN);
        RpfFile.CreateFile(dlc.Root, "content.xml", Encoding.UTF8.GetBytes(ContentXml()));
        RpfFile.CreateFile(dlc.Root, "setup2.xml", Encoding.UTF8.GetBytes(SetupXml()));
        var dir = RpfFile.CreateDirectory(dlc.Root, "x64");
        foreach (var name in new[] { "levels", "gta5", "props" }) dir = RpfFile.CreateDirectory(dir, name);
        var props = RpfFile.CreateNew(dir, Pack + ".rpf", RpfEncryption.OPEN);
        RpfFile.CreateFile(props.Root, Pack + ".ytyp", ytyp);
        foreach (var (name, data) in dictionaries) RpfFile.CreateFile(props.Root, name + ".ytd", data);
        foreach (var m in models.Values) RpfFile.CreateFile(props.Root, m.Name + ".ydr", m.Data);
        DlcList(dlclist, output);
        File.WriteAllText(Path.Combine(output, "parts.json"), JsonSerializer.Serialize(manifest));

        // Read the archive back the way the game does: by structure, every model and texture whole.
        var back = new RpfFile(path, "dlc.rpf");
        back.ScanStructure(null, e => throw new Exception(e));
        var inner = back.Children.Single();
        int read = 0;
        foreach (var e in inner.AllEntries.OfType<RpfFileEntry>().Where(e => e.NameLower.EndsWith(".ydr")))
        {
            var y = new YdrFile();
            y.Load(e.File.ExtractFile(e), e);
            var source = models[Path.GetFileNameWithoutExtension(e.Name)];
            var bounds = y.Drawable.BoundingBoxMax - y.Drawable.BoundingBoxMin;
            if ((e as RpfResourceFileEntry)?.Version != 159 || MathF.Abs(bounds.X - (source.Max[0] - source.Min[0])) > 1e-3f) throw new Exception($"{e.Name} did not survive");
            read++;
        }
        if (read != models.Count) throw new Exception($"{read} of {models.Count} models in the archive");
        Console.WriteLine($"{models.Count} models read back from dlc.rpf, {new FileInfo(path).Length / 1024} KB");
    }

    // ---- models

    static Part Read(JsonElement part)
    {
        float[] Floats(string n) => part.GetProperty(n).EnumerateArray().Select(x => x.GetSingle()).ToArray();
        float[] p = Floats("positions"), n = Floats("normals"), t = Floats("tangents"), uv = Floats("uvs");
        var g = new Geo { Index = part.GetProperty("indices").EnumerateArray().Select(x => x.GetInt32()).ToList() };
        for (int i = 0; i < p.Length / 3; i++)
        {
            g.P.Add(new(p[i * 3], p[i * 3 + 1], p[i * 3 + 2]));
            g.N.Add(new(n[i * 3], n[i * 3 + 1], n[i * 3 + 2]));
            g.T.Add(new(t[i * 4], t[i * 4 + 1], t[i * 4 + 2], t[i * 4 + 3]));
            g.Uv.Add(new(uv[i * 2], uv[i * 2 + 1]));
        }
        return new Part { Name = part.GetProperty("name").GetString()!, Base = part.GetProperty("base").GetString()!, Count = part.GetProperty("count").GetInt32(), Source = part, Geos = { g } };
    }
    /// For looking at the result outside the game: the parts as they are, and the first size of every texture they use.
    static void Preview(string file, List<Part> parts, Textures textures)
    {
        var used = parts.SelectMany(p => p.Geos.Select(g => g.Look?.Base ?? p.Base)).Distinct().ToDictionary(n => n, textures.Picture);
        File.WriteAllText(file, JsonSerializer.Serialize(new
        {
            textures = used.ToDictionary(t => t.Key, t => new { w = t.Value.W, h = t.Value.H, rgb = Convert.ToBase64String(t.Value.Rgb) }),
            parts = parts.Select(p => new { name = p.Name, geos = p.Geos.Select(g => new { texture = g.Look?.Base ?? p.Base, p = g.P.SelectMany(v => new[] { v.X, v.Y, v.Z }), uv = g.Uv.SelectMany(v => new[] { v.X, v.Y }), i = g.Index }) })
        }));
    }

    static Model MakeModel(Part part, string dictionary)
    {
        var name = part.Name;
        var p = part.Geos.SelectMany(g => g.P).SelectMany(v => new[] { v.X, v.Y, v.Z }).ToArray();
        int count = p.Length / 3;
        if (part.Geos.Any(g => g.P.Count > 65535)) throw new Exception($"{name} has too many corners");
        var min = Enumerable.Range(0, 3).Select(a => Enumerable.Range(0, count).Min(i => p[i * 3 + a])).ToArray();
        var max = Enumerable.Range(0, 3).Select(a => Enumerable.Range(0, count).Max(i => p[i * 3 + a])).ToArray();
        var centre = Enumerable.Range(0, 3).Select(a => (min[a] + max[a]) / 2).ToArray();
        float radius = Enumerable.Range(0, count).Max(i => { var d = Sub(p[(i * 3)..(i * 3 + 3)], centre); return MathF.Sqrt(Dot(d, d)); });
        var sb = new StringBuilder("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Drawable>\n");
        sb.Append($" <Name>{name}.#dr</Name>\n <BoundingSphereCenter x=\"{F(centre[0])}\" y=\"{F(centre[1])}\" z=\"{F(centre[2])}\" />\n <BoundingSphereRadius value=\"{F(radius)}\" />\n");
        sb.Append($" <BoundingBoxMin x=\"{F(min[0])}\" y=\"{F(min[1])}\" z=\"{F(min[2])}\" />\n <BoundingBoxMax x=\"{F(max[0])}\" y=\"{F(max[1])}\" z=\"{F(max[2])}\" />\n");
        sb.Append(" <LodDistHigh value=\"9998\" />\n <LodDistMed value=\"9998\" />\n <LodDistLow value=\"9998\" />\n <LodDistVlow value=\"9998\" />\n");
        sb.Append(" <FlagsHigh value=\"1\" />\n <FlagsMed value=\"0\" />\n <FlagsLow value=\"0\" />\n <FlagsVlow value=\"0\" />\n");
        sb.Append(" <ShaderGroup>\n  <Shaders>\n").AppendJoin("", part.Geos.Select(g => g.Shader)).Append("  </Shaders>\n </ShaderGroup>\n");
        sb.Append(" <DrawableModelsHigh>\n  <Item>\n   <RenderMask value=\"255\" />\n   <Flags value=\"0\" />\n   <HasSkin value=\"0\" />\n   <BoneIndex value=\"0\" />\n   <Unknown1 value=\"0\" />\n   <Geometries>\n");
        for (int k = 0; k < part.Geos.Count; k++) Geometry(sb, part.Geos[k], k);
        sb.Append("   </Geometries>\n  </Item>\n </DrawableModelsHigh>\n");
        sb.Append(BoundsXml(min, max, 93)).Append(" <Lights />\n</Drawable>\n");
        return new Model(name, dictionary, SaveLikeStock(XmlYdr.GetYdr(sb.ToString(), ""), part.Geos.Count), min, max);
    }
    static void Geometry(StringBuilder sb, Geo geo, int number)
    {
        var p = geo.P.SelectMany(v => new[] { v.X, v.Y, v.Z }).ToArray();
        var n = geo.N.SelectMany(v => new[] { v.X, v.Y, v.Z }).ToArray();
        var t = geo.T.SelectMany(v => new[] { v.X, v.Y, v.Z, v.W == 0 ? 1 : v.W }).ToArray();
        var uv = geo.Uv.SelectMany(v => new[] { v.X, v.Y }).ToArray();
        int count = geo.P.Count;
        var (lo, hi) = (geo.P.Aggregate(SharpDX.Vector3.Min), geo.P.Aggregate(SharpDX.Vector3.Max));
        float[] min = { lo.X, lo.Y, lo.Z }, max = { hi.X, hi.Y, hi.Z };
        sb.Append($"    <Item>\n     <ShaderIndex value=\"{number}\" />\n");
        sb.Append($"     <BoundingBoxMin x=\"{F(min[0])}\" y=\"{F(min[1])}\" z=\"{F(min[2])}\" w=\"{F(min[0])}\" />\n     <BoundingBoxMax x=\"{F(max[0])}\" y=\"{F(max[1])}\" z=\"{F(max[2])}\" w=\"{F(max[0])}\" />\n");
        sb.Append("     <VertexBuffer>\n      <Flags value=\"0\" />\n      <Layout type=\"GTAV1\">\n       <Position />\n       <Normal />\n       <Colour0 />\n       <TexCoord0 />\n       <Tangent />\n      </Layout>\n      <Data>\n");
        for (int i = 0; i < count; i++)
        {
            float[] nn = n[(i * 3)..(i * 3 + 3)], tt = t[(i * 4)..(i * 4 + 3)];
            // A tangent at right angles to the normal, also where the source has none (those use the flat map).
            float along = Dot(nn, tt);
            for (int a = 0; a < 3; a++) tt[a] -= nn[a] * along;
            float l = MathF.Sqrt(Dot(tt, tt));
            if (l < 1e-4f)
            {
                tt = MathF.Abs(nn[2]) < 0.9f ? new[] { -nn[1], nn[0], 0f } : new[] { 0f, -nn[2], nn[1] };
                l = MathF.Sqrt(Dot(tt, tt));
            }
            sb.Append($"       {F(p[i * 3])} {F(p[i * 3 + 1])} {F(p[i * 3 + 2])}   {F(nn[0])} {F(nn[1])} {F(nn[2])}   255 255 255 255   {F(uv[i * 2])} {F(uv[i * 2 + 1])}   {F(tt[0] / l)} {F(tt[1] / l)} {F(tt[2] / l)} {F(t[i * 4 + 3])}\n");
        }
        sb.Append("      </Data>\n     </VertexBuffer>\n     <IndexBuffer>\n      <Data>\n");
        foreach (var row in geo.Index.Chunk(24)) sb.Append("       ").AppendJoin(' ', row).Append('\n');
        sb.Append("      </Data>\n     </IndexBuffer>\n    </Item>\n");
    }

    // The three header fields the game's own props have and CodeWalker's converter sets differently.
    static readonly byte[] Samplers = { 0, 1, 5, 2, 3, 4 };
    const int ModelsBlocksSizeOffset = 0x9A;
    static byte[] SaveLikeStock(YdrFile ydr, int geometries)
    {
        var drawable = ydr.Drawable;
        drawable.EnsureGen9();
        foreach (var s in drawable.ShaderGroup.Shaders.data_items)
        {
            if (s.Name != JenkHash.GenHash("normal_spec") || s.ParametersList?.G9_Samplers?.Length != Samplers.Length) throw new Exception("Unexpected shader layout");
            s.G9_ParamInfos.Unknown1 = 0;
            s.ParametersList.G9_ParamInfos.Unknown1 = 0;
            s.ParametersList.G9_Samplers = Samplers.ToArray();
        }
        var raw = ResourceBuilder.Build(drawable, 159, false, true);
        int at = 16 + ModelsBlocksSizeOffset;
        if (BitConverter.ToUInt16(raw, at) != drawable.DrawableModelsBlocksSize || drawable.DrawableModelsBlocksSize == 0) throw new Exception("Models block size not where expected");
        raw[at] = raw[at + 1] = 0;
        var packed = ResourceBuilder.Compress(raw[16..]);
        var data = raw[..16].Concat(packed).ToArray();
        var check = new YdrFile();
        check.Load(data);
        var g = check.Drawable.DrawableModels.High.Single().Geometries;
        if (check.Drawable.DrawableModelsBlocksSize != 0 || g.Length != geometries || g.Any(x => x.VerticesCount == 0 || x.IndicesCount == 0)
            || check.Drawable.ShaderGroup.Shaders.data_items.Any(s => !s.ParametersList.G9_Samplers.SequenceEqual(Samplers))
            || check.Drawable.Bound is not BoundComposite c || c.Children.data_items.Single() is not BoundBox box
            || box.CompositeFlags1.Flags1 != 0 || box.CompositeFlags1.Flags2 != 0)
            throw new Exception("A model did not survive a reload");
        return data;
    }

    // An embedded box that collides with nothing. Objects need collision to be created at all.
    static string BoundsXml(float[] min, float[] max, int material)
    {
        var c = new[] { (min[0] + max[0]) / 2, (min[1] + max[1]) / 2, (min[2] + max[2]) / 2 };
        var h = new[] { (max[0] - min[0]) / 2, (max[1] - min[1]) / 2, (max[2] - min[2]) / 2 };
        var d = h.Select(x => x * 2).ToArray();
        float volume = d[0] * d[1] * d[2];
        var inertia = new[] { (d[1] * d[1] + d[2] * d[2]) / 12, (d[0] * d[0] + d[2] * d[2]) / 12, (d[0] * d[0] + d[1] * d[1]) / 12 };
        float radius = MathF.Sqrt(Dot(h, h));
        string Common(string indent, int mat, int flags) =>
            $"{indent}<MaterialIndex value=\"{mat}\" />\n{indent}<MaterialColourIndex value=\"0\" />\n{indent}<ProceduralID value=\"0\" />\n{indent}<RoomID value=\"0\" />\n{indent}<PedDensity value=\"0\" />\n" +
            $"{indent}<UnkFlags value=\"{flags}\" />\n{indent}<PolyFlags value=\"0\" />\n{indent}<UnkType value=\"1\" />\n";
        var sb = new StringBuilder(" <Bounds type=\"Composite\">\n");
        sb.Append($"  <BoxMin x=\"{F(min[0])}\" y=\"{F(min[1])}\" z=\"{F(min[2])}\" />\n  <BoxMax x=\"{F(max[0])}\" y=\"{F(max[1])}\" z=\"{F(max[2])}\" />\n");
        sb.Append($"  <BoxCenter x=\"{F(c[0])}\" y=\"{F(c[1])}\" z=\"{F(c[2])}\" />\n  <SphereCenter x=\"{F(c[0])}\" y=\"{F(c[1])}\" z=\"{F(c[2])}\" />\n  <SphereRadius value=\"{F(radius)}\" />\n");
        sb.Append($"  <Margin value=\"0\" />\n  <Volume value=\"{F(volume)}\" />\n  <Inertia x=\"{F(inertia[0])}\" y=\"{F(inertia[1])}\" z=\"{F(inertia[2])}\" />\n");
        sb.Append(Common("  ", 0, 0));
        sb.Append("  <Children>\n   <Item type=\"Box\">\n");
        sb.Append($"    <BoxMin x=\"{F(-h[0])}\" y=\"{F(-h[1])}\" z=\"{F(-h[2])}\" />\n    <BoxMax x=\"{F(h[0])}\" y=\"{F(h[1])}\" z=\"{F(h[2])}\" />\n");
        sb.Append("    <BoxCenter x=\"0\" y=\"0\" z=\"0\" />\n    <SphereCenter x=\"0\" y=\"0\" z=\"0\" />\n");
        sb.Append($"    <SphereRadius value=\"{F(radius)}\" />\n    <Margin value=\"{F(d.Min() / 8)}\" />\n    <Volume value=\"{F(volume)}\" />\n");
        sb.Append($"    <Inertia x=\"{F(inertia[0])}\" y=\"{F(inertia[1])}\" z=\"{F(inertia[2])}\" />\n");
        sb.Append(Common("    ", material, 18));
        sb.Append($"    <CompositeTransform>\n     1 0 0 0\n     0 1 0 0\n     0 0 1 0\n     {F(c[0])} {F(c[1])} {F(c[2])} 1\n    </CompositeTransform>\n");
        // Type and include flags empty: the box is nothing and collides with
        // nothing, so rays, cameras, peds and vehicles all pass through him.
        sb.Append($"    <CompositeFlags1>NONE</CompositeFlags1>\n");
        sb.Append($"    <CompositeFlags2>NONE</CompositeFlags2>\n");
        sb.Append("   </Item>\n  </Children>\n </Bounds>\n");
        return sb.ToString();
    }

    static string YtypXml(IEnumerable<Model> models)
    {
        var sb = new StringBuilder("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<CMapTypes>\n <extensions />\n <archetypes>\n");
        foreach (var d in models)
        {
            var c = new[] { (d.Min[0] + d.Max[0]) / 2, (d.Min[1] + d.Max[1]) / 2, (d.Min[2] + d.Max[2]) / 2 };
            float r = MathF.Sqrt(Dot(Sub(d.Max, c), Sub(d.Max, c)));
            // 549584896: the flags of prop_golf_ball and prop_roadcone02a. Without "dynamic" CREATE_OBJECT gave nothing.
            sb.Append("  <Item type=\"CBaseArchetypeDef\">\n   <lodDist value=\"300\" />\n   <flags value=\"549584896\" />\n   <specialAttribute value=\"0\" />\n");
            sb.Append($"   <bbMin x=\"{F(d.Min[0])}\" y=\"{F(d.Min[1])}\" z=\"{F(d.Min[2])}\" />\n   <bbMax x=\"{F(d.Max[0])}\" y=\"{F(d.Max[1])}\" z=\"{F(d.Max[2])}\" />\n");
            sb.Append($"   <bsCentre x=\"{F(c[0])}\" y=\"{F(c[1])}\" z=\"{F(c[2])}\" />\n   <bsRadius value=\"{F(r)}\" />\n   <hdTextureDist value=\"60\" />\n");
            sb.Append($"   <name>{d.Name}</name>\n   <textureDictionary>{d.Dictionary}</textureDictionary>\n   <clipDictionary />\n   <drawableDictionary />\n   <physicsDictionary />\n");
            sb.Append($"   <assetType>ASSET_TYPE_DRAWABLE</assetType>\n   <assetName>{d.Name}</assetName>\n   <extensions />\n   <padding0 value=\"0\" />\n   <padding1 value=\"0\" />\n  </Item>\n");
        }
        return sb.Append($" </archetypes>\n <name>{Pack}</name>\n <dependencies />\n <compositeEntityTypes itemType=\"CCompositeEntityType\" />\n</CMapTypes>\n").ToString();
    }

    // ---- pack

    // A level pack is mounted once and kept across save loads.
    static string ContentXml()
    {
        return "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<CDataFileMgr__ContentsOfDataFileXml>\n  <disabledFiles />\n  <includedXmlFiles />\n  <includedDataFiles />\n  <dataFiles>\n" +
        $"    <Item>\n      <filename>dlc_{Pack}:/%PLATFORM%/levels/gta5/props/{Pack}.rpf</filename>\n      <fileType>RPF_FILE</fileType>\n      <overlay value=\"false\" />\n      <disabled value=\"true\" />\n      <persistent value=\"true\" />\n    </Item>\n" +
        $"    <Item>\n      <filename>dlc_{Pack}:/%PLATFORM%/levels/gta5/props/{Pack}.ityp</filename>\n      <fileType>DLC_ITYP_REQUEST</fileType>\n      <overlay value=\"false\" />\n      <disabled value=\"true\" />\n      <persistent value=\"false\" />\n      <contents>CONTENTS_PROPS</contents>\n    </Item>\n" +
        "  </dataFiles>\n  <contentChangeSets>\n    <Item>\n" +
        $"      <changeSetName>{InitChangeSet}</changeSetName>\n      <filesToDisable />\n      <filesToEnable />\n" +
        "      <txdToLoad />\n      <txdToUnload />\n      <residentResources />\n      <unregisterResources />\n    </Item>\n    <Item>\n" +
        $"      <changeSetName>{StreamingChangeSet}</changeSetName>\n      <filesToDisable />\n      <filesToEnable>\n" +
        $"        <Item>dlc_{Pack}:/%PLATFORM%/levels/gta5/props/{Pack}.rpf</Item>\n        <Item>dlc_{Pack}:/%PLATFORM%/levels/gta5/props/{Pack}.ityp</Item>\n" +
        "      </filesToEnable>\n      <txdToLoad />\n      <txdToUnload />\n      <residentResources />\n      <unregisterResources />\n    </Item>\n  </contentChangeSets>\n  <patchFiles />\n</CDataFileMgr__ContentsOfDataFileXml>\n";
    }

    static string InitChangeSet => $"CCS_{Pack.ToUpperInvariant()}_INIT";
    static string StreamingChangeSet => $"CCS_{Pack.ToUpperInvariant()}_STREAMING";

    // Same groups, type and timestamp format as the title-update packs; the
    // order follows patch2026_01 (42).
    static string SetupXml() =>
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<SSetupData>\n" +
        $"  <deviceName>dlc_{Pack}</deviceName>\n  <datFile>content.xml</datFile>\n  <timeStamp>03/10/2026 12:00:00</timeStamp>\n  <nameHash>{Pack}</nameHash>\n" +
        "  <contentChangeSets />\n  <contentChangeSetGroups>\n    <Item>\n      <NameHash>GROUP_EARLY_ON</NameHash>\n      <ContentChangeSets>\n" +
        $"        <Item>{InitChangeSet}</Item>\n" +
        "      </ContentChangeSets>\n    </Item>\n    <Item>\n      <NameHash>GROUP_UPDATE_STREAMING</NameHash>\n      <ContentChangeSets>\n" +
        $"        <Item>{StreamingChangeSet}</Item>\n" +
        "      </ContentChangeSets>\n    </Item>\n  </contentChangeSetGroups>\n  <startupScript />\n  <scriptCallstackSize value=\"0\" />\n" +
        "  <type>EXTRACONTENT_LEVEL_PACK</type>\n  <order value=\"43\" />\n  <minorOrder value=\"0\" />\n  <isLevelPack value=\"true\" />\n" +
        "  <dependencyPackHash />\n  <requiredVersion />\n  <subPackCount value=\"0\" />\n</SSetupData>\n";

    // The game's own list, byte for byte, plus one line.
    static void DlcList(string source, string output)
    {
        var list = File.ReadAllText(source);
        int close = list.LastIndexOf("</Paths>", StringComparison.Ordinal);
        if (close < 0 || list.Contains($"dlcpacks:/{Pack}/")) throw new Exception("dlclist.xml is not the game's own");
        var line = list.Contains("\r\n") ? "\r\n" : "\n";
        list = list[..close] + $"\t<Item>dlcpacks:/{Pack}/</Item>{line}\t" + list[close..];
        var folder = Path.Combine(output, "newmods", "common", "data");
        Directory.CreateDirectory(folder);
        var bom = File.ReadAllBytes(source).AsSpan().StartsWith(new byte[] { 0xEF, 0xBB, 0xBF });
        File.WriteAllText(Path.Combine(folder, "dlclist.xml"), list, new UTF8Encoding(bom));
    }

    static XmlDocument Xml(string text)
    {
        var doc = new XmlDocument();
        doc.LoadXml(text);
        return doc;
    }
}
