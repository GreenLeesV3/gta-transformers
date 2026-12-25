// Puts GTA's car into a character: his vehicle's panels become pieces of the car, and car parts on the robot become the car's own.
using System.Text.Json;
using CodeWalker.GameFiles;
using SharpDX;

/// What one material of the pack looks like. Texture names are the pack's own.
sealed record Look(string Base, string Spec, string Normal, float Falloff, float Shine, float Bump);
/// One material's corners of a part, in the part's own space.
sealed class Geo
{
    public Look? Look;
    public string Shader = "";
    public List<Vector3> P = new(), N = new();
    public List<Vector4> T = new();
    public List<Vector2> Uv = new();
    public List<int> Index = new();
}
sealed class Part
{
    public string Name = "", Base = "";
    public int Count;
    public List<Geo> Geos = new();
    public JsonElement Source;
}
sealed class Kit
{
    readonly GameCar car;
    /// The wheels as seen from further away: he wears a dozen of them.
    readonly GameCar far;
    readonly string plate;
    readonly List<Part> parts;
    readonly Dictionary<string, Part> byName;
    readonly JsonElement poses, recipe;
    readonly Func<string, Vector2, Vector3> colour;
    /// GTA's car in his own: metres forward and up.
    public float Forward, Up;
    /// A plane: it has no road to stand on, and lies on his jet by its outline. `Up` is then from the place the library reports to GTA's.
    public readonly bool Flies;
    /// The part with GTA's rotor, the hub of his own, and his blades.
    public List<string> Rotor = new();
    /// How much bigger than a car.
    float scale = 1;
    readonly Dictionary<(string, string, string), Look> looks = new();
    readonly Textures textures;

    public Kit(GameCar car, GameCar far, string plate, List<Part> parts, string posesFile, string recipeFile, Textures textures)
    {
        (this.car, this.far, this.plate, this.parts, this.textures) = (car, far, plate, parts, textures);
        Badges(car);
        byName = parts.ToDictionary(p => p.Name);
        poses = JsonDocument.Parse(File.ReadAllBytes(posesFile)).RootElement;
        recipe = JsonDocument.Parse(File.ReadAllBytes(recipeFile)).RootElement;
        colour = textures.Colour;
        Flies = recipe.TryGetProperty("flies", out var f) && f.GetBoolean();
        // Flaps that hang open in GTA's model: degrees about the plane's length, at their hinge.
        if (recipe.TryGetProperty("shut", out var shut))
            foreach (var x in shut.EnumerateObject())
            {
                var hinge = car.Bones[x.Name].TranslationVector;
                var q = Quaternion.RotationAxis(Vector3.UnitY, x.Value.GetSingle() * MathF.PI / 180);
                foreach (var g in car.Groups.Where(g => g.Bone == x.Name))
                {
                    g.P = g.P.Select(p => Turn(p - hinge, q) + hinge).ToList();
                    g.N = g.N.Select(n => Turn(n, q)).ToList();
                    g.T = g.T.Select(t => new Vector4(Turn(new Vector3(t.X, t.Y, t.Z), q), t.W)).ToList();
                }
            }
        // What is not there in flight.
        if (recipe.TryGetProperty("away", out var away)) foreach (var b in away.EnumerateArray()) car.Groups.RemoveAll(g => g.Bone == b.GetString());
    }

    // ---- materials

    Look? LookOf(GameCar.Group g)
    {
        string M(string k) => g.Maps.GetValueOrDefault(k, "");
        var key = (g.Shader + g.Paint + g.Under, M("DiffuseSampler") + M("PlateBgSampler"), M("BumpSampler"));
        if (looks.TryGetValue(key, out var l)) return l;
        string Map(string name, string usage, string other) => car.Textures.TryGetValue(name, out var t) ? textures.FromGame(t, usage) : other;
        if (g.Shader == "vehicle_badges" && car.Textures.TryGetValue(M("DiffuseSampler"), out var badge)) l = new(textures.Badge(badge, g.Paint, g.Under), Textures.Bright, Textures.Flat, 160, 1.0f, 0);
        else if (g.Shader.Contains("licenseplate") && car.Textures.TryGetValue("plate01", out var back) && car.Textures.TryGetValue("vehicle_generic_plate_font", out var font)) l = new(textures.Plate(back, font, plate), Textures.Dull, Map("plate01_n", "NORMAL", Textures.Flat), 60, 0.5f, 1);
        else if (g.Shader == "vehicle_paint8" && car.Textures.TryGetValue(M("DiffuseSampler"), out var wear) && car.Textures.TryGetValue(M("SnowSampler0"), out var strips)) l = new(textures.Skin(wear, strips, g.Paint == 2 ? 2 : 1), Textures.Bright, Map(M("BumpSampler"), "NORMAL", Textures.Flat), 90, 0.55f, 1);
        else if (g.Shader == "vehicle_paint9" && car.Textures.TryGetValue(M("DiffuseSampler"), out wear) && car.Textures.TryGetValue(M("SnowSampler0"), out strips)) l = new(textures.Panelled(wear, strips, g.Paint == 2 ? 2 : 1), Textures.Bright, Map(M("BumpSampler"), "NORMAL", Textures.Flat), 90, 0.55f, 1);
        else if (g.Shader.StartsWith("vehicle_paint") && g.Paint == 2) l = new(Textures.Stripes, Textures.Bright, Textures.Flat, 160, 1.0f, 0);
        else if (g.Shader.StartsWith("vehicle_paint")) l = new(Textures.Paint, Textures.Bright, Textures.Flat, 160, 1.0f, 0);
        // The edges of doors and lids carry the paint too.
        else if (g.Shader == "vehicle_shuts") l = new(Textures.Paint, Textures.Bright, Map(M("BumpSampler"), "NORMAL", Textures.Flat), 160, 0.8f, 1);
        else if (g.Shader.Contains("glass")) l = new(Textures.Glass, Textures.Bright, Textures.Flat, 240, 1.2f, 0);
        else if (Inner(g)) l = new(Map(M("DiffuseSampler"), "DIFFUSE", Textures.Inside), Textures.Dull, Textures.Flat, 20, 0.3f, 0);
        else if (g.Shader.Contains("lights")) l = new(Map(M("DiffuseSampler"), "DIFFUSE", Textures.Glass), Textures.Bright, Textures.Flat, 200, 1.0f, 0);
        else l = new(Map(M("DiffuseSampler"), "DIFFUSE", Textures.Inside), Map(M("SpecSampler"), "SPECULAR", Textures.Dull), Map(M("BumpSampler"), "NORMAL", Textures.Flat), 80, 0.8f, 1);
        return looks[key] = l;
    }
    static bool Inner(GameCar.Group g) => g.Shader.Contains("interior") || g.Shader.Contains("detail2") || g.Shader.Contains("dash") || g.Shader == "vehicle_decal";
    // The lamps are seen through their glass, which is clear; the windows are black on GTA's car too (the plugin asks for that).
    static bool Seen(GameCar.Group g) => !g.Shader.Contains("dash") && !g.Shader.Contains("blurredrotor") && g.Shader != "vehicle_decal" && g.Shader != "vehicle_vehglass_inner" && !(g.Bone.StartsWith("headlight") && g.Shader.Contains("glass"));

    /// Every badge on its own, with the paint it sits on, and a hair above it.
    static void Badges(GameCar car)
    {
        var under = car.Groups.Where(g => g.Shader.StartsWith("vehicle_paint") || g.Shader == "vehicle_mesh").ToList();
        foreach (var g in car.Groups.Where(g => g.Shader == "vehicle_badges").ToList())
        {
            car.Groups.Remove(g);
            foreach (var piece in Pieces(g))
            {
                var o = new GameCar.Group { Shader = g.Shader, Bone = g.Bone, Maps = g.Maps, Paint = g.Paint, P = g.P.Select((p, i) => p + g.N[i] * 0.0025f).ToList(), N = g.N, Uv = g.Uv, T = g.T, Index = piece.SelectMany(t => g.Index.GetRange(t * 3, 3)).ToList() };
                var middle = o.Index.Aggregate(Vector3.Zero, (s, i) => s + g.P[i]) / o.Index.Count;
                var normal = Vector3.Normalize(o.Index.Aggregate(Vector3.Zero, (s, i) => s + g.N[i]));
                float least = float.MaxValue;
                foreach (var u in under)
                    for (int t = 0; t < u.Index.Count; t += 3)
                    {
                        Vector3 a = u.P[u.Index[t]], b = u.P[u.Index[t + 1]], c = u.P[u.Index[t + 2]];
                        if (Vector3.Dot(Vector3.Normalize(Vector3.Cross(b - a, c - a)), normal) < 0.5f) continue;
                        Collision.ClosestPointPointTriangle(ref middle, ref a, ref b, ref c, out var at);
                        float d = (at - middle).Length();
                        if (d < least) (least, o.Under) = (d, u.Shader == "vehicle_mesh" ? 0 : u.Paint);
                    }
                car.Groups.Add(o);
            }
        }
    }

    // ---- poses

    static (Quaternion Q, Vector3 P) Pose(JsonElement e)
    {
        float[] F(string k) => e.GetProperty(k).EnumerateArray().Select(x => x.GetSingle()).ToArray();
        float[] p = F("position"), q = F("rotation");
        return (new Quaternion(q[0], q[1], q[2], q[3]), new Vector3(p[0], p[1], p[2]));
    }
    static Vector3 Turn(Vector3 v, Quaternion q) => Vector3.Transform(v, q);
    IEnumerable<(Part Part, Quaternion Q, Vector3 P)> At(string moment) =>
        poses.GetProperty(moment).EnumerateArray().Where(e => byName.ContainsKey(e.GetProperty("name").GetString()!)).Select(e => { var (q, p) = Pose(e); return (byName[e.GetProperty("name").GetString()!], q, p); }).SelectMany(x => pieces.Where(c => c.Of == x.Item1).Select(c => (c.Piece, x.q, x.p)).Prepend(x));
    /// Pieces taken out of his parts for as long as the kit works on them: they move with the part they are from.
    readonly List<(Part Piece, Part Of)> pieces = new();
    /// Some of his parts are several things at once, such as both engines. "split": boxes in his standing pose, or the biggest thing of a part; that becomes a part of its own, called "name/".
    void Take(JsonElement split)
    {
        foreach (var x in split.EnumerateObject())
        {
            var c = x.Value;
            var of = Named(c.GetProperty("of")).Single();
            Vector3 V(string n) { var v = c.GetProperty(n).EnumerateArray().Select(e => e.GetSingle()).ToArray(); return new(v[0], v[1], v[2]); }
            var biggest = c.TryGetProperty("biggest", out _) ? Biggest(of) : null;
            var (lo, hi) = biggest == null ? (V("lo"), V("hi")) : default;
            var (_, q, at) = At("robot").First(y => y.Part == of);
            var piece = new Part { Name = x.Name + "/" + of.Name, Base = of.Base, Count = of.Count, Source = of.Source };
            foreach (var g in of.Geos.ToList())
            {
                var there = g.P.Select(v => Turn(v, q) + at).Select(v => Vector3.Min(v, lo) == lo && Vector3.Max(v, hi) == hi).ToArray();
                var (mine, rest) = (new List<int>(), new List<int>());
                for (int t = 0; t < g.Index.Count; t += 3) ((biggest != null ? biggest.Contains((g, t)) : there[g.Index[t]] && there[g.Index[t + 1]] && there[g.Index[t + 2]]) ? mine : rest).AddRange(g.Index.GetRange(t, 3));
                if (mine.Count == 0) continue;
                of.Geos.Remove(g);
                if (rest.Count > 0) of.Geos.Add(Used(g, rest));
                piece.Geos.Add(Used(g, mine));
            }
            if (piece.Geos.Count == 0) throw new Exception($"nothing of {of.Name} in {x.Name}");
            pieces.Add((piece, of));
            parts.Add(piece);
        }
    }
    /// The triangles of the largest thing in a part that hangs together, whatever it is painted with.
    static HashSet<(Geo, int)> Biggest(Part part)
    {
        var all = part.Geos.SelectMany(g => Enumerable.Range(0, g.Index.Count / 3).Select(t => (G: g, At: t * 3))).ToList();
        var root = Enumerable.Range(0, all.Count).ToArray();
        int Find(int i) { while (root[i] != i) i = root[i] = root[root[i]]; return i; }
        var corner = new Dictionary<(int, int, int), int>();
        for (int i = 0; i < all.Count; i++)
            for (int k = 0; k < 3; k++)
            {
                var p = all[i].G.P[all[i].G.Index[all[i].At + k]] * 500;
                var key = ((int)MathF.Round(p.X), (int)MathF.Round(p.Y), (int)MathF.Round(p.Z));
                if (corner.TryGetValue(key, out int o)) root[Find(i)] = Find(o); else corner[key] = i;
            }
        float Area((Geo G, int At) t) { Vector3 P(int k) => t.G.P[t.G.Index[t.At + k]]; return Vector3.Cross(P(1) - P(0), P(2) - P(0)).Length(); }
        return Enumerable.Range(0, all.Count).GroupBy(Find).MaxBy(x => x.Sum(i => Area(all[i])))!.Select(i => all[i]).ToHashSet();
    }
    static Geo Used(Geo g, List<int> index)
    {
        var used = index.Distinct().ToList(); var at = used.Select((i, k) => (i, k)).ToDictionary(x => x.i, x => x.k);
        return new Geo { Look = g.Look, Shader = g.Shader, P = used.Select(i => g.P[i]).ToList(), N = used.Select(i => g.N[i]).ToList(), T = used.Select(i => g.T[i]).ToList(), Uv = used.Select(i => g.Uv[i]).ToList(), Index = index.Select(i => at[i]).ToList() };
    }
    static List<Vector3> Points(Part p) => p.Geos.SelectMany(g => g.P).ToList();
    static (Vector3 Lo, Vector3 Hi) Box(IEnumerable<Vector3> p) { var l = p.ToList(); return (l.Aggregate(Vector3.Min), l.Aggregate(Vector3.Max)); }
    static bool Round(Part p, out Vector3 middle, out Vector3 axle, out float radius) => Round(Points(p), out middle, out axle, out radius);
    /// The axle is the thinnest direction; round when the outline across it is.
    static bool Round(List<Vector3> v, out Vector3 middle, out Vector3 axle, out float radius)
    {
        var a = Axes(v);
        var ext = a.Select(x => (Lo: v.Min(p => Vector3.Dot(p, x)), Hi: v.Max(p => Vector3.Dot(p, x)))).ToArray();
        int thin = Enumerable.Range(0, 3).MinBy(i => ext[i].Hi - ext[i].Lo);
        var other = Enumerable.Range(0, 3).Where(i => i != thin).ToArray();
        var m = Vector3.Zero;
        for (int i = 0; i < 3; i++) m += a[i] * ((ext[i].Lo + ext[i].Hi) / 2);
        float r = v.Max(p => { var d = p - m; return (d - a[thin] * Vector3.Dot(d, a[thin])).Length(); });
        (middle, axle, radius) = (m, a[thin], r);
        float w = ext[other[0]].Hi - ext[other[0]].Lo, h = ext[other[1]].Hi - ext[other[1]].Lo;
        return MathF.Abs(w - h) < 0.06f * w && MathF.Abs(r * 2 - w) < 0.12f * w && w > ext[thin].Hi - ext[thin].Lo;
    }
    static Vector3[] Axes(List<Vector3> v)
    {
        // Jacobi on the covariance.
        var mean = v.Aggregate(Vector3.Zero, (s, p) => s + p) / v.Count;
        var m = new double[3, 3];
        foreach (var p in v) { var d = p - mean; for (int i = 0; i < 3; i++) for (int j = 0; j < 3; j++) m[i, j] += d[i] * d[j]; }
        var u = new double[3, 3] { { 1, 0, 0 }, { 0, 1, 0 }, { 0, 0, 1 } };
        for (int sweep = 0; sweep < 30; sweep++)
            foreach (var (p, q) in new[] { (0, 1), (0, 2), (1, 2) })
            {
                if (Math.Abs(m[p, q]) < 1e-12) continue;
                double t = 0.5 * Math.Atan2(2 * m[p, q], m[q, q] - m[p, p]), c = Math.Cos(t), s = Math.Sin(t);
                for (int k = 0; k < 3; k++) { double a = m[k, p], b = m[k, q]; m[k, p] = c * a - s * b; m[k, q] = s * a + c * b; }
                for (int k = 0; k < 3; k++) { double a = m[p, k], b = m[q, k]; m[p, k] = c * a - s * b; m[q, k] = s * a + c * b; }
                for (int k = 0; k < 3; k++) { double a = u[k, p], b = u[k, q]; u[k, p] = c * a - s * b; u[k, q] = s * a + c * b; }
            }
        return Enumerable.Range(0, 3).Select(i => Vector3.Normalize(new Vector3((float)u[0, i], (float)u[1, i], (float)u[2, i]))).ToArray();
    }

    // ---- the vehicle form

    public void Run()
    {
        if (Flies)
        {
            // Both by the middle of their outlines. His is there from the end of the change.
            var (hisLo, hisHi) = Box(At("becomes_car").SelectMany(x => Points(x.Part).Select(v => Turn(v, x.Q) + x.P)));
            var (lo, hi) = Box(car.Groups.Where(g => g.Shader.StartsWith("vehicle_paint")).SelectMany(g => g.P));
            var to = (hisLo + hisHi) / 2 - (lo + hi) / 2;
            scale = (hisHi.Y - hisLo.Y) / 4.7f;
            (Forward, Up) = (to.Y, to.Z);
            foreach (var moment in new[] { "becomes_car", "car" })
            {
                // He may be higher or lower at another moment.
                float height = poses.GetProperty("height").GetProperty(moment).GetSingle();
                Up = to.Z - poses.GetProperty("height").GetProperty("becomes_car").GetSingle() + height;
                Split(moment, new(), new());
            }
            Up = to.Z - poses.GetProperty("height").GetProperty("becomes_car").GetSingle();
            Console.WriteLine($"  GTA's plane: {Forward:0.000} m forward of the place he reports, {Up:0.000} m up; {hi.Y - lo.Y:0.0} m long, his {hisHi.Y - hisLo.Y:0.0}");
            Robot(new(), 1);
            return;
        }
        // The car's wheels tell where it stands: middle between the axles, and the ground.
        var own = At("car").Where(x => Round(x.Part, out _, out _, out var r) && r > 0.25f).Select(x => { Round(x.Part, out var m, out _, out var r); return (At: Turn(m, x.Q) + x.P, R: r); }).ToList();
        if (own.Count < 4) throw new Exception($"His car has {own.Count} wheels");
        var wheels = car.Bones.Where(b => b.Key is "wheel_lf" or "wheel_rf" or "wheel_lr" or "wheel_rr").ToDictionary(b => b.Key, b => b.Value.TranslationVector);
        var wheel = car.Groups.Where(g => g.Bone == "wheel_lf").ToList();
        float radius = Box(wheel.SelectMany(g => g.P)).Hi.Z;
        Forward = (own.Max(w => w.At.Y) + own.Min(w => w.At.Y)) / 2 - (wheels["wheel_lf"].Y + wheels["wheel_lr"].Y) / 2;
        Up = radius - wheels.Values.Min(w => w.Z);
        Console.WriteLine($"  GTA's car stands {Forward:0.000} m forward of him, {Up:0.000} m up; wheels {own[0].R:0.00} m his, {radius:0.00} m GTA's");
        foreach (var moment in new[] { "becomes_car", "car" }) Split(moment, wheels, wheel);
        var small = far.Groups.Where(g => g.Bone == "wheel_lf").ToList();
        Robot(small, Box(small.SelectMany(g => g.P)).Hi.Z);
    }
    void Split(string moment, Dictionary<string, Vector3> wheels, List<GameCar.Group> wheel)
    {
        // What he also wears as a robot, folded away inside, stays as it is.
        var worn = new[] { "robot", "becomes_robot" }.SelectMany(At).Select(x => x.Part).ToHashSet();
        var there = At(moment).Where(x => !worn.Contains(x.Part)).ToList();
        var to = new Vector3(0, Forward, Up);
        var made = there.Select(x => x.Part).Distinct().ToDictionary(p => p, _ => new Dictionary<(Look, bool), Geo>());
        var done = new HashSet<Part>();
        // Wheels first. A part that is there four times is one wheel, seen from its own side.
        foreach (var (part, q, p) in there)
        {
            if (Flies || !Round(part, out var m, out _, out var r) || r < 0.25f || !done.Add(part)) continue;
            var at = Turn(m, q) + p;
            var name = wheels.MinBy(w => (w.Value + to - at).Length()).Key;
            var target = there.Count(x => x.Part == part) > 1 ? at : wheels[name] + to;
            var back = Quaternion.Invert(q);
            // The model is the left front wheel; the right ones are turned half round.
            var side = wheels[name].X > 0 ? Quaternion.RotationAxis(Vector3.UnitZ, MathF.PI) : Quaternion.Identity;
            foreach (var g in wheel) Add(made[part], g, Enumerable.Range(0, g.Index.Count / 3), v => Turn(Turn(v, side) + target - p, back), n => Turn(Turn(n, side), back), false);
            // Brakes, seen between the spokes. They stand where the wheel stands.
            foreach (var g in car.Groups.Where(g => g.Bone == name.Replace("wheel", "hub"))) Add(made[part], g, Enumerable.Range(0, g.Index.Count / 3), v => Turn(v - wheels[name] + target - p, back), n => Turn(n, back), false);
        }
        // Everything else goes to the panel it lies on. His car, fitted into GTA's box, decides.
        var samples = new List<(Vector3 P, Vector3 N, Part Part)>();
        var random = new Random(1);
        var several = there.GroupBy(x => x.Part).Where(g => g.Count() > 1).Select(g => g.Key).ToHashSet();
        foreach (var (part, q, p) in there.Where(x => !done.Contains(x.Part) && !several.Contains(x.Part)))
            foreach (var (a, b, c) in Triangles(part))
            {
                Vector3 x = Turn(a, q) + p, y = Turn(b, q) + p, z = Turn(c, q) + p, n = Vector3.Cross(y - x, z - x);
                float area = n.Length() / 2;
                if (area < 1e-7f) continue;
                n /= area * 2;
                for (int k = 0; k < 1 + (int)(area / (0.0008f * scale * scale)); k++) { float u = random.NextFloat(0, 1), v = random.NextFloat(0, 1); if (u + v > 1) (u, v) = (1 - u, 1 - v); samples.Add((x + (y - x) * u + (z - x) * v, n, part)); }
            }
        var shell = car.Groups.Where(g => Seen(g) && !g.Bone.StartsWith("wheel") && !g.Bone.StartsWith("hub") && !(Inner(g) && !g.Bone.StartsWith("door")) && g.Bone is not ("steeringwheel" or "extra_ten" or "extra_11")).ToList();
        var (hisLo, hisHi) = Box(samples.Select(s => s.P));
        var (carLo, carHi) = Box(shell.Where(g => g.Shader.StartsWith("vehicle_paint")).SelectMany(g => g.P));
        Vector3 Fit(Vector3 v) { var k = (v - carLo) / (carHi - carLo); return hisLo + k * (hisHi - hisLo); }
        var grid = samples.Select(s => (P: s.P / scale, s.N, s.Part)).GroupBy(s => Cell(s.P)).ToDictionary(g => g.Key, g => g.ToArray());
        foreach (var g in shell)
        {
            var fine = Finer(g, Flies ? 0.5f : 0.22f);
            var pick = new Part?[fine.Index.Count / 3];
            var area = new float[pick.Length];
            for (int t = 0; t < pick.Length; t++)
            {
                Vector3 a = fine.P[fine.Index[t * 3]], b = fine.P[fine.Index[t * 3 + 1]], c = fine.P[fine.Index[t * 3 + 2]], n = Vector3.Cross(b - a, c - a);
                area[t] = n.Length() / 2;
                if (area[t] > 0) n.Normalize();
                pick[t] = Nearest(grid, Fit((a + b + c) / 3) / scale, n);
            }
            // Small things that hang together, such as a handle or a lamp, stay in one piece.
            foreach (var piece in Pieces(fine))
            {
                float sum = piece.Sum(t => area[t]);
                if (sum > 0.12f * scale && !g.Bone.StartsWith("door") && !g.Bone.StartsWith("window")) continue;
                var most = piece.GroupBy(t => pick[t]).MaxBy(x => x.Sum(t => area[t]))!.Key;
                foreach (var t in piece) pick[t] = most;
            }
            // "turns": it sits on the piece of his that turns there, also when he wears that as a robot.
            if (moment == "becomes_car" && recipe.TryGetProperty("turns", out var turns) && turns.TryGetProperty(g.Bone, out var head)) { OnAxle(g, Named(head).Single(), to); continue; }
            // A rotor goes round as one: with what lies nearest to its middle.
            if (g.Bone.StartsWith("rotor")) Array.Fill(pick, Nearest(grid, Fit(car.Bones[g.Bone].TranslationVector) / scale, Vector3.UnitZ));
            foreach (var x in Enumerable.Range(0, pick.Length).GroupBy(t => pick[t]))
            {
                if (x.Key == null) continue;
                var (_, q, p) = there.First(y => y.Part == x.Key);
                var back = Quaternion.Invert(q);
                Add(made[x.Key], fine, x, v => Turn(v + to - p, back), n => Turn(n, back), g.Shader.StartsWith("vehicle_paint") || g.Shader.Contains("glass"));
            }
        }
        int empty = 0;
        foreach (var (part, geos) in made)
        {
            part.Geos = geos.Values.Where(g => g.Index.Count > 0).ToList();
            if (part.Geos.Count == 0) empty++;
        }
        Console.WriteLine($"  {moment}: {made.Count} panels, {made.Values.Sum(m => m.Values.Sum(g => g.Index.Count)) / 3} triangles of GTA's car, {empty} panels without any");
        parts.RemoveAll(p => p.Geos.Count == 0);
    }
    /// GTA's rotor on the flat round part that turns in his: its axle on that part's, or it would wobble, and as high as on GTA's vehicle.
    void OnAxle(GameCar.Group g, Part part, Vector3 to)
    {
        var (_, q, p) = At("becomes_car").First(x => x.Part == part);
        if (!axles.TryGetValue(part, out var a))
        {
            if (!Round(part, out var middle, out var axle, out _)) throw new Exception($"{part.Name} is not round");
            (middle, axle) = (Turn(middle, q) + p, Turn(axle, q));
            if (axle.Z < 0) axle = -axle;
            // The blades are far out, all round: the thinnest direction of the whole is GTA's axle.
            var all = car.Groups.Where(x => x.Bone == g.Bone && Seen(x)).SelectMany(x => x.P).ToList();
            var own = Axes(all).MinBy(x => all.Max(v => Vector3.Dot(v, x)) - all.Min(v => Vector3.Dot(v, x)));
            if (own.Z < 0) own = -own;
            var hub = car.Bones[g.Bone].TranslationVector;
            var there = hub + to;
            axles[part] = a = (hub, Between(own, axle), middle + axle * ((there.Z - middle.Z) / axle.Z));
            Console.WriteLine($"  {g.Bone}: on {part.Name}, turned {MathF.Acos(Math.Clamp(Vector3.Dot(own, axle), -1, 1)) * 180 / MathF.PI:0.0} degrees, its middle {(a.At - there).Length():0.00} m off GTA's");
        }
        var back = Quaternion.Invert(q);
        var geos = new Dictionary<(Look, bool), Geo>();
        Add(geos, g, Enumerable.Range(0, g.Index.Count / 3), v => Turn(Turn(v - a.Hub, a.Turn) + a.At - p, back), n => Turn(Turn(n, a.Turn), back), g.Shader.StartsWith("vehicle_paint"));
        part.Geos.AddRange(geos.Values);
    }
    readonly Dictionary<Part, (Vector3 Hub, Quaternion Turn, Vector3 At)> axles = new();
    static (int, int, int) Cell(Vector3 p) => ((int)MathF.Floor(p.X / 0.1f), (int)MathF.Floor(p.Y / 0.1f), (int)MathF.Floor(p.Z / 0.1f));
    static Part? Nearest(Dictionary<(int, int, int), (Vector3 P, Vector3 N, Part Part)[]> grid, Vector3 p, Vector3 n)
    {
        var (x, y, z) = Cell(p);
        Part? best = null;
        float least = float.MaxValue;
        for (int r = 0; r < 12 && (best == null || r * 0.1f - 0.1f < least); r++)
            for (int i = -r; i <= r; i++) for (int j = -r; j <= r; j++) for (int k = -r; k <= r; k++)
                    if (Math.Max(Math.Abs(i), Math.Max(Math.Abs(j), Math.Abs(k))) == r && grid.TryGetValue((x + i, y + j, z + k), out var list))
                        foreach (var s in list)
                        {
                            float d = (s.P - p).Length() + 0.12f * (1 - Vector3.Dot(s.N, n));
                            if (d < least) (least, best) = (d, s.Part);
                        }
        return best;
    }
    static IEnumerable<(Vector3, Vector3, Vector3)> Triangles(Part p) => p.Geos.SelectMany(g => Enumerable.Range(0, g.Index.Count / 3).Select(t => (g.P[g.Index[t * 3]], g.P[g.Index[t * 3 + 1]], g.P[g.Index[t * 3 + 2]])));

    /// Long triangles are cut in two until none is longer: the seams between panels follow better.
    static GameCar.Group Finer(GameCar.Group g, float longest)
    {
        var o = new GameCar.Group { Shader = g.Shader, Bone = g.Bone, Maps = g.Maps, Paint = g.Paint, Under = g.Under, P = g.P.ToList(), N = g.N.ToList(), Uv = g.Uv.ToList(), T = g.T.ToList() };
        var half = new Dictionary<(int, int), int>();
        var open = new Stack<(int, int, int)>(Enumerable.Range(0, g.Index.Count / 3).Reverse().Select(t => (g.Index[t * 3], g.Index[t * 3 + 1], g.Index[t * 3 + 2])));
        while (open.TryPop(out var t))
        {
            var (a, b, c) = t;
            float ab = (o.P[a] - o.P[b]).Length(), bc = (o.P[b] - o.P[c]).Length(), ca = (o.P[c] - o.P[a]).Length();
            if (MathF.Max(ab, MathF.Max(bc, ca)) <= longest) { o.Index.AddRange(new[] { a, b, c }); continue; }
            // The longest side first.
            if (bc >= ab && bc >= ca) (a, b, c) = (b, c, a); else if (ca >= ab && ca >= bc) (a, b, c) = (c, a, b);
            var key = (Math.Min(a, b), Math.Max(a, b));
            if (!half.TryGetValue(key, out int m))
            {
                half[key] = m = o.P.Count;
                o.P.Add((o.P[a] + o.P[b]) / 2); o.N.Add(Vector3.Normalize(o.N[a] + o.N[b])); o.Uv.Add((o.Uv[a] + o.Uv[b]) / 2);
                var s = o.T[a] + o.T[b]; o.T.Add(new Vector4(s.X / 2, s.Y / 2, s.Z / 2, o.T[a].W));
            }
            open.Push((a, m, c)); open.Push((m, b, c));
        }
        return o;
    }
    static List<List<int>> Pieces(GameCar.Group g)
    {
        var root = Enumerable.Range(0, g.Index.Count / 3).ToArray();
        int Find(int i) { while (root[i] != i) i = root[i] = root[root[i]]; return i; }
        var corner = new Dictionary<(int, int, int), int>();
        for (int i = 0; i < g.Index.Count; i++)
        {
            var p = g.P[g.Index[i]] * 2000;
            var key = ((int)MathF.Round(p.X), (int)MathF.Round(p.Y), (int)MathF.Round(p.Z));
            if (corner.TryGetValue(key, out int t)) root[Find(i / 3)] = Find(t); else corner[key] = i / 3;
        }
        return Enumerable.Range(0, root.Length).GroupBy(Find).Select(x => x.ToList()).ToList();
    }
    /// Copies triangles into a part. With `backs`, their insides too, dark: a panel is seen from both sides when he unfolds.
    void Add(Dictionary<(Look, bool), Geo> into, GameCar.Group g, IEnumerable<int> triangles, Func<Vector3, Vector3> place, Func<Vector3, Vector3> turn, bool backs, bool painted = false)
    {
        var look = LookOf(g)!;
        foreach (var inside in backs ? new[] { false, true } : new[] { false })
        {
            var l = inside && painted ? new Look(g.Paint == 2 ? Textures.Stripes : Textures.Paint, Textures.Bright, Textures.Flat, 120, 0.7f, 0) : inside ? new Look(Textures.Inside, Textures.Dull, Textures.Flat, 20, 0.3f, 0) : look;
            if (!into.TryGetValue((l, inside), out var o)) into[(l, inside)] = o = new Geo { Look = l };
            var known = new Dictionary<int, int>();
            foreach (var t in triangles)
                for (int k = 0; k < 3; k++)
                {
                    int at = g.Index[t * 3 + (inside ? 2 - k : k)];
                    if (!known.TryGetValue(at, out int n))
                    {
                        known[at] = n = o.P.Count;
                        var normal = Vector3.Normalize(turn(g.N[at]));
                        o.P.Add(place(g.P[at]) - (inside ? normal * 0.004f : Vector3.Zero));
                        o.N.Add(inside ? -normal : normal);
                        o.Uv.Add(g.Uv[at]);
                        // Painted surfaces have no tangents; a zero one would make the light go wrong.
                        var s = turn(new Vector3(g.T[at].X, g.T[at].Y, g.T[at].Z));
                        s -= normal * Vector3.Dot(s, normal);
                        if (s.Length() < 0.1f) s = Vector3.Cross(normal, MathF.Abs(normal.Z) < 0.9f ? Vector3.UnitZ : Vector3.UnitX);
                        s.Normalize();
                        o.T.Add(new Vector4(s.X, s.Y, s.Z, g.T[at].W < 0 ? -1 : 1));
                    }
                    o.Index.Add(n);
                }
        }
    }

    // ---- the robot

    IEnumerable<Part> Named(JsonElement list) => Named(list.EnumerateArray().Select(x => x.GetString()!));
    IEnumerable<Part> Named(IEnumerable<string> list) => list.Select(x => x.TrimEnd('*')).SelectMany(n => { var f = parts.Where(p => p.Name.StartsWith(n)).ToList(); return f.Count == 1 ? f : throw new Exception($"{n}: {f.Count} parts"); });
    void Robot(List<GameCar.Group> wheel, float radius)
    {
        var wheels = Named(recipe.GetProperty("wheels")).ToList();
        var pairs = Named(recipe.GetProperty("wheel_pairs")).ToList();
        foreach (var part in wheels.Concat(pairs))
        {
            var geos = new Dictionary<(Look, bool), Geo>();
            var points = Points(part);
            var groups = new List<List<Vector3>> { points };
            if (pairs.Contains(part))
            {
                // Two wheels in one part: apart along its longest side.
                var axes = Axes(points);
                var along = axes.MaxBy(a => points.Max(p => Vector3.Dot(p, a)) - points.Min(p => Vector3.Dot(p, a)));
                float mid = (points.Max(p => Vector3.Dot(p, along)) + points.Min(p => Vector3.Dot(p, along))) / 2;
                groups = points.GroupBy(p => Vector3.Dot(p, along) > mid).Select(g => g.ToList()).ToList();
            }
            var whole = Box(points); var centre = (whole.Lo + whole.Hi) / 2;
            foreach (var group in groups)
            {
                bool round = Round(group, out var m, out var axle, out var r);
                if (!round) Console.WriteLine($"  {part.Name}: not quite round, {r:0.00} m");
                // Its face away from the middle of him, where that is known; the model looks along -X.
                var outward = groups.Count > 1 ? m - centre : Outward(part, m, axle);
                if (Vector3.Dot(outward, axle) < 0) axle = -axle;
                var turn = Between(-Vector3.UnitX, axle);
                float k = r / radius;
                foreach (var g in wheel) Add(geos, g, Enumerable.Range(0, g.Index.Count / 3), v => Turn(v * k, turn) + m, n => Turn(n, turn), false);
            }
            part.Geos = geos.Values.ToList();
        }
        foreach (var p in Named(recipe.GetProperty("gone")).ToList()) parts.Remove(p);
        if (recipe.TryGetProperty("split", out var split)) Take(split);
        foreach (var panel in recipe.GetProperty("panels").EnumerateArray())
        {
            var fits = new List<(Part Part, List<Laid> Fits)>();
            // `free`: every direction has its own size, for blades. `least`: how much smaller than on the vehicle a piece may be.
            // Bigger pieces may lie further off. `whole`: not only what is painted counts.
            float most = panel.TryGetProperty("off", out var o) ? o.GetSingle() : 0.09f;
            bool whole = panel.TryGetProperty("whole", out var a) && a.GetBoolean();
            // Which way of the plane has to point which way on the robot, where the outline alone cannot tell: three numbers each, and how nearly. On the plane right, forward, up,
            // on the robot outward, to his front, up; the left piece and the left part are the mirror image.
            var ways = panel.TryGetProperty("ways", out var list) ? list.EnumerateArray().Select(v => v.EnumerateArray().Select(x => x.GetSingle()).ToArray()).ToList() : new();
            var pair = Named(panel.GetProperty("parts")).Select(p => { var (_, q, at) = At("robot").First(y => y.Part == p); var (lo, hi) = Box(Points(p).Select(v => Turn(v, q) + at)); return (Part: p, Q: q, Middle: (lo + hi) / 2); }).ToList();
            List<(Vector3, Vector3, float)> Ways(Part part, string source)
            {
                if (ways.Count == 0) return new();
                var (_, q, middle) = pair.First(x => x.Part == part);
                // On its own it has no side: his right, front and up as they are.
                if (pair.Count == 1) return ways.Select(w => (Vector3.Normalize(new Vector3(w[0], w[1], w[2])), Turn(Vector3.Normalize(new Vector3(w[3], w[4], w[5])), Quaternion.Invert(q)), w.Length > 6 ? w[6] : 0.6f)).ToList();
                var out_ = middle - pair.First(x => x.Part != part).Middle;
                out_ = Vector3.Normalize(new Vector3(out_.X, out_.Y, 0));
                bool left = middle.X < pair.First(x => x.Part != part).Middle.X;
                var front = Vector3.Cross(Vector3.UnitZ, left ? -out_ : out_);
                var (lo, hi) = Box(From(source).SelectMany(g => g.P));
                float side = lo.X + hi.X < -0.1f ? -1 : 1;
                return ways.Select(w => (Vector3.Normalize(new Vector3(w[0] * side, w[1], w[2])), Turn(Vector3.Normalize(out_ * w[3] + front * w[4] + Vector3.UnitZ * w[5]), Quaternion.Invert(q)), w.Length > 6 ? w[6] : 0.6f)).ToList();
            }
            foreach (var part in Named(panel.GetProperty("parts")).ToList())
                fits.Add((part, panel.GetProperty("from").EnumerateArray().Select(x => Fit(part, x.GetString()!, 500, whole, Ways(part, x.GetString()!), panel.TryGetProperty("straight", out _), panel.TryGetProperty("least", out var least) ? least.GetSingle() : 0.45f, panel.TryGetProperty("free", out _))).ToList()));
            // A pair takes a left and a right piece, whichever way round lies better.
            bool cross = fits.Count == 2 && fits[0].Fits.Count == 2 && fits[0].Fits[1].Score + fits[1].Fits[0].Score < fits[0].Fits[0].Score + fits[1].Fits[1].Score;
            for (int i = 0; i < fits.Count; i++)
            {
                var f = fits.Count == fits[i].Fits.Count ? fits[i].Fits[cross ? 1 - i : i] : fits[i].Fits.MinBy(x => x.Score)!;
                if (f.Score > most) throw new Exception($"{fits[i].Part.Name}: {f.Source} lies {f.Score * 100:0.0} cm off");
                Panel(fits[i].Part, f);
            }
        }
        foreach (var (piece, of) in pieces) { of.Geos.AddRange(piece.Geos); parts.Remove(piece); }
        pieces.Clear();
        // One blade is there twice, under two names.
        if (recipe.TryGetProperty("same", out var same))
            foreach (var x in same.EnumerateObject()) Named(new[] { x.Name }).Single().Geos = Named(new[] { x.Value.GetString()! }).Single().Geos.ToList();
        // What the plugin has to know to fold his blades.
        if (recipe.TryGetProperty("folds", out var folds))
            Rotor = recipe.GetProperty("turns").EnumerateObject().SelectMany(x => Named(x.Value)).Concat(Named(folds.GetProperty("hub"))).Concat(Named(folds.GetProperty("blades"))).Select(p => p.Name).ToList();
        foreach (var x in recipe.GetProperty("extras").EnumerateArray()) Extra(x);
        foreach (var x in recipe.GetProperty("plates").EnumerateArray()) Number(x);
    }
    /// "wing_lf-vehicle_mesh+boot": those bones' surfaces, without a material.
    List<GameCar.Group> From(string source)
    {
        // "@fin": the triangles of some bones within a box, or of one texture there; "with" another such cut.
        if (source.StartsWith('@'))
        {
            var c = recipe.GetProperty("cuts").GetProperty(source[1..]);
            Vector3 V(string n) { var v = c.GetProperty(n).EnumerateArray().Select(x => x.GetSingle()).ToArray(); return new(v[0], v[1], v[2]); }
            var (lo, hi, of) = (V("lo"), V("hi"), c.GetProperty("of").EnumerateArray().Select(x => x.GetString()).ToHashSet());
            var texture = c.TryGetProperty("texture", out var t) ? t.GetString() : null;
            bool In(Vector3 p) => Vector3.Min(p, lo) == lo && Vector3.Max(p, hi) == hi;
            var cut = new List<GameCar.Group>();
            foreach (var g in car.Groups.Where(g => of.Contains(g.Bone) && Seen(g) && (texture == null || g.Maps.GetValueOrDefault("DiffuseSampler") == texture)))
            {
                var index = Enumerable.Range(0, g.Index.Count / 3).Where(k => In(g.P[g.Index[k * 3]]) && In(g.P[g.Index[k * 3 + 1]]) && In(g.P[g.Index[k * 3 + 2]])).SelectMany(k => g.Index.GetRange(k * 3, 3)).ToList();
                if (index.Count == 0) continue;
                // Only the corners that are used: the fit goes by them.
                var used = index.Distinct().ToList(); var at = used.Select((i, k) => (i, k)).ToDictionary(x => x.i, x => x.k);
                cut.Add(new GameCar.Group { Shader = g.Shader, Bone = g.Bone, Maps = g.Maps, Paint = g.Paint, Under = g.Under, P = used.Select(i => g.P[i]).ToList(), N = used.Select(i => g.N[i]).ToList(), Uv = used.Select(i => g.Uv[i]).ToList(), T = used.Select(i => g.T[i]).ToList(), Index = index.Select(i => at[i]).ToList() });
            }
            if (c.TryGetProperty("with", out var more)) cut.AddRange(From("@" + more.GetString()));
            return cut.Count > 0 ? cut : throw new Exception($"nothing in {source}");
        }
        var bones = source.Split('+').Select(s => s.Split('-')).ToDictionary(s => s[0], s => s[1..]);
        var found = car.Groups.Where(g => bones.TryGetValue(g.Bone, out var without) && !without.Contains(g.Shader) && Seen(g)).ToList();
        foreach (var b in bones.Keys) if (!found.Any(g => g.Bone == b)) throw new Exception($"GTA's car has no {b}");
        return found;
    }
    /// A piece of the car where he had none: fixed to one of his parts, placed in the robot's own standing pose.
    /// His own number plate is painted in a corner of a big picture. Those triangles get the car's plate instead.
    void Number(JsonElement x)
    {
        var look = LookOf(car.Groups.First(g => g.Shader.Contains("licenseplate")));
        var c = x.GetProperty("picture").EnumerateArray().Select(v => v.GetSingle()).ToArray();
        // Where a corner lies on the plate, 0 to 1 both ways.
        Vector2 On(Vector2 uv) => new((uv.X - MathF.Floor(uv.X) - c[0]) / (c[2] - c[0]), (uv.Y - MathF.Floor(uv.Y) - c[1]) / (c[3] - c[1]));
        foreach (var part in Named(x.GetProperty("on")).ToList())
        {
            var made = new List<Geo>();
            foreach (var g in part.Geos)
            {
                var (rest, n) = (new List<int>(), new Geo { Look = look, Shader = "licenseplate" });
                for (int t = 0; t < g.Index.Count; t += 3)
                {
                    var corners = g.Index.GetRange(t, 3);
                    if (!corners.All(i => On(g.Uv[i]) is var p && MathF.Min(p.X, p.Y) > -0.05f && MathF.Max(p.X, p.Y) < 1.05f)) { rest.AddRange(corners); continue; }
                    foreach (int i in corners) { n.Index.Add(n.P.Count); n.P.Add(g.P[i]); n.N.Add(g.N[i]); n.T.Add(g.T[i]); n.Uv.Add(On(g.Uv[i])); }
                }
                if (n.Index.Count == 0) continue;
                g.Index = rest;
                made.Add(n);
            }
            if (made.Count == 0) throw new Exception($"{part.Name}: no number plate found");
            part.Geos.AddRange(made);
        }
    }
    void Extra(JsonElement x)
    {
        float[] F(string n) => x.GetProperty(n).EnumerateArray().Select(v => v.GetSingle()).ToArray();
        var (at, turn) = (F("at"), F("turn"));
        float size = x.GetProperty("size").GetSingle();
        var part = Named(x.GetProperty("on")).Single();
        var groups = From(x.GetProperty("from").GetString()!);
        var (lo, hi) = Box(groups.SelectMany(g => g.P));
        var middle = (lo + hi) / 2;
        float D(float v) => v * MathF.PI / 180;
        // About X, then Y, then Z.
        var q = Quaternion.RotationAxis(Vector3.UnitX, D(turn[0])) * Quaternion.RotationAxis(Vector3.UnitY, D(turn[1])) * Quaternion.RotationAxis(Vector3.UnitZ, D(turn[2]));
        var (_, pq, pp) = At("robot").First(y => y.Part == part);
        var back = Quaternion.Invert(pq);
        var place = new Vector3(at[0], at[1], at[2]);
        var geos = new Dictionary<(Look, bool), Geo>();
        foreach (var g in groups) Add(geos, g, Enumerable.Range(0, g.Index.Count / 3), v => Turn(Turn((v - middle) * size, q) + place - pp, back), n => Turn(Turn(n, q), back), g.Shader != "vehicle_badges", true);
        part.Geos.AddRange(geos.Values);
    }
    Vector3 Outward(Part part, Vector3 middle, Vector3 axle)
    {
        foreach (var moment in new[] { "robot", "becomes_robot" })
            foreach (var (p, q, at) in At(moment).Where(x => x.Part == part))
            {
                var w = Turn(middle, q) + at;
                return Turn(new Vector3(w.X, 0, 0), Quaternion.Invert(q));
            }
        return axle;
    }
    static Quaternion Between(Vector3 a, Vector3 b)
    {
        float d = Vector3.Dot(a, b);
        if (d < -0.9999f) return Quaternion.RotationAxis(Vector3.UnitZ, MathF.PI);
        var c = Vector3.Cross(a, b);
        return Quaternion.Normalize(new Quaternion(c.X, c.Y, c.Z, 1 + d));
    }
    /// A panel of the car in place of one of his: the turn, size and place at which their painted outsides lie on each other best.
    sealed record Laid(string Source, float Score, Vector3 Size, List<GameCar.Group> From, Func<Vector3, Vector3> Place, Func<Vector3, Vector3> Turn);
    void Panel(Part part, Laid f)
    {
        var geos = new Dictionary<(Look, bool), Geo>();
        foreach (var g in f.From) Add(geos, g, Enumerable.Range(0, g.Index.Count / 3), f.Place, f.Turn, (!g.Bone.StartsWith("door") || g.Shader.Contains("glass")) && g.Shader != "vehicle_badges", !g.Shader.Contains("glass"));
        part.Geos = geos.Values.ToList();
        Console.WriteLine($"  {part.Name}: {f.Source}, off by {f.Score * 100:0.0} cm on average, size {f.Size.X:0.00} {f.Size.Y:0.00} {f.Size.Z:0.00}");
    }
    /// For choosing: which panels of the car lie well on which of his painted parts.
    public void Survey(IEnumerable<string> sources)
    {
        var robot = At("robot").Where(x => x.Part.Geos.Sum(g => g.Index.Count) >= 60).ToList();
        foreach (var line in robot.AsParallel().AsOrdered().WithDegreeOfParallelism(6).Select(x =>
        {
            var f = sources.Select(s => Fit(x.Part, s, 150)).OrderBy(l => l.Score).Take(3).Where(l => l.Score < 0.1f).ToList();
            var (lo, hi) = Box(Points(x.Part).Select(v => Turn(v, x.Q) + x.P)); var m = (lo + hi) / 2;
            return f.Count == 0 ? null : $"{x.Part.Name[..11]} at {m.X:0.00} {m.Y:0.00} {m.Z:0.00} size {hi.X - lo.X:0.00} {hi.Y - lo.Y:0.00} {hi.Z - lo.Z:0.00}: " + string.Join(", ", f.Select(l => $"{l.Source} {l.Score * 100:0.0} cm x{l.Size.X:0.0}"));
        })) if (line != null) Console.WriteLine(line);
    }
    Laid Fit(Part part, string source, int points = 500, bool whole = false, List<(Vector3 Way, Vector3 Aim, float Least)>? ways = null, bool straight = false, float least = 0.45f, bool free = false)
    {
        var random = new Random(2);
        List<(Vector3 P, Vector3 N)> Sample(IEnumerable<(Vector3, Vector3, Vector3)> triangles, int count)
        {
            var list = triangles.Select(t => (t, A: Vector3.Cross(t.Item2 - t.Item1, t.Item3 - t.Item1))).Where(x => x.A.Length() > 1e-8f).ToList();
            var sums = new float[list.Count]; float s = 0;
            for (int i = 0; i < list.Count; i++) sums[i] = s += list[i].A.Length();
            return Enumerable.Range(0, count).Select(_ =>
            {
                int i = Array.BinarySearch(sums, random.NextFloat(0, s)); if (i < 0) i = ~i; i = Math.Min(i, list.Count - 1);
                float u = random.NextFloat(0, 1), v = random.NextFloat(0, 1); if (u + v > 1) (u, v) = (1 - u, 1 - v);
                var (a, b, c) = list[i].t;
                return (a + (b - a) * u + (c - a) * v, Vector3.Normalize(list[i].A));
            }).ToList();
        }
        // Only what is painted counts on his side.
        var painted = part.Geos.SelectMany(g => Enumerable.Range(0, g.Index.Count / 3).Where(t =>
        {
            if (whole) return true;
            var c = colour(part.Base, (g.Uv[g.Index[t * 3]] + g.Uv[g.Index[t * 3 + 1]] + g.Uv[g.Index[t * 3 + 2]]) / 3);
            return textures.IsPaint(c);
        }).Select(t => (g.P[g.Index[t * 3]], g.P[g.Index[t * 3 + 1]], g.P[g.Index[t * 3 + 2]]))).ToList();
        var best = new Laid(source, float.MaxValue, default, new(), v => v, v => v);
        if (painted.Sum(t => Vector3.Cross(t.Item2 - t.Item1, t.Item3 - t.Item1).Length()) < 0.1f) return best;
        var his = Sample(painted, points);
        {
            var groups = From(source);
            var paint = groups.Where(g => whole || g.Shader.StartsWith("vehicle_paint")).SelectMany(g => Enumerable.Range(0, g.Index.Count / 3).Select(t => (g.P[g.Index[t * 3]], g.P[g.Index[t * 3 + 1]], g.P[g.Index[t * 3 + 2]]))).ToList();
            var cars = Sample(paint, points);
            var (a, b) = (Axes(cars.Select(x => x.P).ToList()), Axes(his.Select(x => x.P).ToList()));
            (float Lo, float Hi)[] Ends(List<(Vector3 P, Vector3 N)> v, Vector3[] ax) => ax.Select(x => (v.Min(p => Vector3.Dot(p.P, x)), v.Max(p => Vector3.Dot(p.P, x)))).ToArray();
            // As round as it is long, a piece has no axes of its own: then the plane's.
            if (straight) a = new[] { Vector3.UnitX, Vector3.UnitY, Vector3.UnitZ };
            var (ea, eb) = (Ends(cars, a), Ends(his, b));
            Vector3 Mid(Vector3[] ax, (float Lo, float Hi)[] e) => ax[0] * ((e[0].Lo + e[0].Hi) / 2) + ax[1] * ((e[1].Lo + e[1].Hi) / 2) + ax[2] * ((e[2].Lo + e[2].Hi) / 2);
            Vector3 ma = Mid(a, ea), mb = Mid(b, eb);
            foreach (var order in new[] { (0, 1, 2), (0, 2, 1), (1, 0, 2), (1, 2, 0), (2, 0, 1), (2, 1, 0) })
                for (int sign = 0; sign < 8; sign++)
                {
                    var to = new[] { b[order.Item1] * ((sign & 1) == 0 ? 1 : -1), b[order.Item2] * ((sign & 2) == 0 ? 1 : -1), b[order.Item3] * ((sign & 4) == 0 ? 1 : -1) };
                    if (Vector3.Dot(Vector3.Cross(a[0], a[1]), a[2]) * Vector3.Dot(Vector3.Cross(to[0], to[1]), to[2]) < 0) continue;
                    var idx = new[] { order.Item1, order.Item2, order.Item3 };
                    // One size for all directions, from the two long sides, with a little stretch allowed.
                    var ratio = Enumerable.Range(0, 3).Select(i => (eb[idx[i]].Hi - eb[idx[i]].Lo) / MathF.Max(0.05f, ea[i].Hi - ea[i].Lo)).ToArray();
                    int thin = Enumerable.Range(0, 3).MinBy(i => ea[i].Hi - ea[i].Lo);
                    float size = MathF.Exp(Enumerable.Range(0, 3).Where(i => i != thin).Average(i => MathF.Log(ratio[i])));
                    var scale = ratio.Select((r, i) => i == thin ? size : free ? r : Math.Clamp(r, size * 0.8f, size * 1.25f)).ToArray();
                    if (size < least || size > 1.6f) continue;
                    Vector3 Map(Vector3 v) { var d = v - ma; return mb + to[0] * (Vector3.Dot(d, a[0]) * scale[0]) + to[1] * (Vector3.Dot(d, a[1]) * scale[1]) + to[2] * (Vector3.Dot(d, a[2]) * scale[2]); }
                    Vector3 Dir(Vector3 v) => Vector3.Normalize(to[0] * Vector3.Dot(v, a[0]) + to[1] * Vector3.Dot(v, a[1]) + to[2] * Vector3.Dot(v, a[2]));
                    if (ways?.Any(w => Vector3.Dot(Dir(w.Way), w.Aim) < w.Least) == true) continue;
                    var moved = cars.Select(x => (P: Map(x.P), N: Dir(x.N))).ToList();
                    var shift = Vector3.Zero;
                    float score = 0;
                    for (int turn = 0; turn < 6; turn++)
                    {
                        float s1 = 0, s2 = 0; var sum = Vector3.Zero;
                        foreach (var x in moved) { var (d, w) = Closest(his, x.P + shift, x.N); s1 += d; sum += w; }
                        foreach (var x in his) { var (d, w) = Closest(moved, x.P - shift, x.N); s2 += d; sum -= w; }
                        score = (s1 / moved.Count + s2 / his.Count) / 2;
                        shift += sum / (moved.Count + his.Count);
                    }
                    if (score < best.Score)
                    {
                        best = new Laid(source, score, new Vector3(scale[0], scale[1], scale[2]), groups, v => Map(v) + shift, Dir);
                    }
                }
        }
        return best;
    }
    static (float, Vector3) Closest(List<(Vector3 P, Vector3 N)> list, Vector3 p, Vector3 n)
    {
        float least = float.MaxValue; var way = Vector3.Zero;
        foreach (var x in list)
        {
            var d = x.P - p;
            float k = d.Length() + 0.1f * (1 - Vector3.Dot(x.N, n));
            if (k < least) (least, way) = (k, d);
        }
        return (least, way);
    }
}
