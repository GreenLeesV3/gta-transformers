// A character's textures in GTA's form, and the material text that uses them.
using System.Globalization;
using System.Text;
using System.Text.Json;
using CodeWalker.GameFiles;

sealed class Textures
{
    public const string Flat = "tft_flat", Dull = "tft_dull", Bright = "tfk_bright", Paint = "tfk_paint", Stripes = "tfk_stripes", Glass = "tfk_glass", Inside = "tfk_inside";
    /// His painted areas take this colour; null leaves them as they are.
    readonly byte[]? paint;
    /// The car's second colour.
    readonly byte[] stripes;
    readonly string folder;
    readonly JsonElement list;
    // Name -> (width, height, levels, format, usage, data)
    readonly SortedDictionary<string, (int W, int H, int Levels, string Format, string Usage, byte[] Data)> made = new();
    public int Count => made.Count;

    /// Which of his colours are paint, when it is not the yellow this began with: hue from and to with their soft edges (degrees), how strong and how light at least.
    readonly float[]? painted;
    public Textures(string folder, JsonElement list, byte[]? paint = null, byte[]? stripes = null, float[]? painted = null)
    {
        this.painted = painted;
        this.stripes = stripes ?? new byte[] { 12, 12, 12 };
        this.paint = paint;
        this.folder = folder;
        this.list = list;
        made[Flat] = (4, 4, 1, "D3DFMT_A8R8G8B8", "NORMAL", Enumerable.Repeat(new byte[] { 255, 128, 128, 255 }, 16).SelectMany(x => x).ToArray());
        // For what has no highlight map, such as tyres.
        made[Dull] = (4, 4, 1, "D3DFMT_A8R8G8B8", "SPECULAR", Enumerable.Repeat(new byte[] { 24, 24, 24, 255 }, 16).SelectMany(x => x).ToArray());
    }

    /// The pictures of his weapons' fire and smoke, for DRAW_TEXTURED_POLY. GTA only knows one way to blend them: what the original
    /// adds to the picture (names ending in a) has its brightness moved into its alpha, and only its hue left as colour.
    public static Textures Effects(string folder, JsonElement list)
    {
        var all = new Textures(folder, list);
        all.made.Clear();
        foreach (var t in list.EnumerateObject())
        {
            int N(string k) => t.Value.GetProperty(k).GetInt32();
            int w = N("width"), h = N("height"), format = N("format");
            if (format is not (71 or 72 or 77 or 78)) throw new Exception($"{t.Name}: format {format} is not handled");
            var data = File.ReadAllBytes(Path.Combine(folder, t.Name[..20] + ".bin"));
            var (rgb, a) = (Decode(format, data, w, h), format < 77 ? Holes(data, w, h) : BlockAlpha(data, w, h));
            if (t.Name.Length == 21)
                for (int i = 0; i < a.Length; i++)
                {
                    int top = Math.Max(rgb[i * 3], Math.Max(rgb[i * 3 + 1], rgb[i * 3 + 2]));
                    for (int k = 0; k < 3 && top > 0; k++) rgb[i * 3 + k] = (byte)(rgb[i * 3 + k] * 255 / top);
                    a[i] = (byte)(a[i] * top / 255);
                }
            // Smaller copies: colours count as much as they are seen.
            var levels = new List<byte[]>();
            int lw = w, lh = h;
            var (c, s) = (new float[w * h * 3], new float[w * h]);
            for (int i = 0; i < s.Length; i++) { s[i] = a[i]; for (int k = 0; k < 3; k++) c[i * 3 + k] = rgb[i * 3 + k] * (a[i] + 0.01f); }
            while (true)
            {
                var d = new byte[lw * lh * 4];
                for (int i = 0; i < s.Length; i++) { for (int k = 0; k < 3; k++) d[i * 4 + 2 - k] = (byte)Math.Clamp(c[i * 3 + k] / (s[i] + 0.01f), 0, 255); d[i * 4 + 3] = (byte)Math.Clamp(s[i], 0, 255); }
                levels.Add(d);
                if (Math.Min(lw, lh) <= 8) break;
                int nw = lw / 2, nh = lh / 2;
                var (nc, ns) = (new float[nw * nh * 3], new float[nw * nh]);
                for (int i = 0; i < ns.Length; i++)
                    foreach (int o in new[] { 0, 1, lw, lw + 1 })
                    {
                        int from = i / nw * 2 * lw + i % nw * 2 + o;
                        ns[i] += s[from] / 4;
                        for (int k = 0; k < 3; k++) nc[i * 3 + k] += c[from * 3 + k] / 4;
                    }
                (lw, lh, c, s) = (nw, nh, nc, ns);
            }
            all.made[t.Name] = (w, h, levels.Count, "D3DFMT_A8R8G8B8", "DIFFUSE", levels.SelectMany(l => l).ToArray());
        }
        return all;
    }
    // One colour each: the car's paint, its windows, the unseen side of a panel, and a smooth shine.
    void Plain(string name)
    {
        if (made.ContainsKey(name) || !name.StartsWith("tfk_") || name.StartsWith("tfk_g_")) return;
        var c = name switch { Paint => paint ?? new byte[] { 255, 170, 8 }, Stripes => stripes, Glass => new byte[] { 14, 18, 22 }, Inside => new byte[] { 26, 26, 28 }, _ => new byte[] { 200, 200, 200 } };
        made[name] = (4, 4, 1, "D3DFMT_A8R8G8B8", name == Bright ? "SPECULAR" : "DIFFUSE", Enumerable.Repeat(new byte[] { c[2], c[1], c[0], 255 }, 16).SelectMany(x => x).ToArray());
    }
    static byte[] Alpha(Texture t)
    {
        var a = new byte[t.Width * t.Height];
        var d = t.Data.FullData;
        if (t.Format == TextureFormat.D3DFMT_A8R8G8B8) { for (int i = 0; i < a.Length; i++) a[i] = d[i * 4 + 3]; return a; }
        if (t.Format != TextureFormat.D3DFMT_DXT5) { Array.Fill(a, (byte)255); return a; }
        return BlockAlpha(d, t.Width, t.Height);
    }
    static byte[] BlockAlpha(ReadOnlySpan<byte> d, int w, int h)
    {
        var a = new byte[w * h];
        for (int b = 0; b < w / 4 * (h / 4); b++)
        {
            int o = b * 16, a0 = d[o], a1 = d[o + 1];
            ulong bits = 0;
            for (int k = 0; k < 6; k++) bits |= (ulong)d[o + 2 + k] << 8 * k;
            for (int i = 0; i < 16; i++)
            {
                int c = (int)(bits >> 3 * i & 7);
                int v = c == 0 ? a0 : c == 1 ? a1 : a0 > a1 ? ((8 - c) * a0 + (c - 1) * a1) / 7 : c == 6 ? 0 : c == 7 ? 255 : ((6 - c) * a0 + (c - 1) * a1) / 5;
                a[(b / (w / 4) * 4 + i / 4) * w + b % (w / 4) * 4 + i % 4] = (byte)v;
            }
        }
        return a;
    }
    // DXT1 can only leave places out altogether.
    static byte[] Holes(ReadOnlySpan<byte> d, int w, int h)
    {
        var a = new byte[w * h];
        for (int b = 0; b < w / 4 * (h / 4); b++)
        {
            int o = b * 8; bool solid = (d[o] | d[o + 1] << 8) > (d[o + 2] | d[o + 3] << 8);
            uint bits = BitConverter.ToUInt32(d[(o + 4)..]);
            for (int i = 0; i < 16; i++) a[(b / (w / 4) * 4 + i / 4) * w + b % (w / 4) * 4 + i % 4] = (byte)(solid || (bits >> 2 * i & 3) != 3 ? 255 : 0);
        }
        return a;
    }
    /// A picture of the game's as red, green and blue; one that only has an alpha as grey.
    public static byte[] Pixels(Texture t) => t.Format == TextureFormat.D3DFMT_A8 ? t.Data.FullData.Take(t.Width * t.Height).SelectMany(a => new[] { a, a, a }).ToArray() : Colours(t);
    static byte[] Colours(Texture t) => Decode(t.Format == TextureFormat.D3DFMT_DXT1 ? 71 : t.Format == TextureFormat.D3DFMT_DXT5 ? 77 : throw new Exception($"{t.Name}: {t.Format} is not handled"), t.Data.FullData, t.Width, t.Height);
    // A picture of our own with its smaller copies.
    string Make(string name, int w, int h, byte[] rgb)
    {
        var all = new MemoryStream();
        int levels = 0;
        for (int lw = w, lh = h; ; )
        {
            for (int i = 0; i < lw * lh; i++) { all.WriteByte(rgb[i * 3 + 2]); all.WriteByte(rgb[i * 3 + 1]); all.WriteByte(rgb[i * 3]); all.WriteByte(255); }
            levels++;
            if (Math.Min(lw, lh) <= 4) break;
            int nw = lw / 2, nh = lh / 2;
            var half = new byte[nw * nh * 3];
            for (int y = 0; y < nh; y++) for (int x = 0; x < nw; x++) for (int k = 0; k < 3; k++)
                        half[(y * nw + x) * 3 + k] = (byte)((rgb[(y * 2 * lw + x * 2) * 3 + k] + rgb[(y * 2 * lw + x * 2 + 1) * 3 + k] + rgb[((y * 2 + 1) * lw + x * 2) * 3 + k] + rgb[((y * 2 + 1) * lw + x * 2 + 1) * 3 + k] + 2) / 4);
            (rgb, lw, lh) = (half, nw, nh);
        }
        made[name] = (w, h, levels, "D3DFMT_A8R8G8B8", "DIFFUSE", all.ToArray());
        return name;
    }
    byte[] Slot(int slot) => slot switch { 1 => paint ?? new byte[] { 255, 170, 8 }, 2 => stripes, _ => new byte[] { 26, 26, 28 } };
    /// A badge is a picture with holes, which this material cannot show: the colour under it is put into the holes.
    public string Badge(Texture t, int tint, int under)
    {
        var name = $"tfk_b_{t.Name.ToLowerInvariant()}_{tint}{under}";
        if (made.ContainsKey(name)) return name;
        var (rgb, a, below) = (Colours(t), Alpha(t), Slot(under));
        for (int i = 0; i < a.Length; i++)
            for (int k = 0; k < 3; k++)
            {
                int own = tint is 1 or 2 ? rgb[i * 3 + k] * Slot(tint)[k] / 255 : rgb[i * 3 + k];
                rgb[i * 3 + k] = (byte)((own * a[i] + below[k] * (255 - a[i])) / 255);
            }
        return Make(name, t.Width, t.Height, rgb);
    }
    /// A jet's skin: the paint, worn, with the strips along its panels a shade lighter **[how GTA mixes the strips in is guessed]**.
    public string Skin(Texture wear, Texture strips, int slot)
    {
        var name = $"tfk_s_{wear.Name.ToLowerInvariant()}_{slot}";
        if (made.ContainsKey(name)) return name;
        var (from, mask, to) = (Pixels(wear), Pixels(strips), Slot(slot));
        const int N = 1024;
        var rgb = new byte[N * N * 3];
        double usual = 0;
        for (int i = 0; i < from.Length; i += 3 * 97) usual += from[i];
        usual /= (from.Length + 3 * 97 - 1) / (3 * 97);
        for (int y = 0; y < N; y++)
            for (int x = 0; x < N; x++)
            {
                float worn = 0, strip = 0;
                for (int j = 0; j < 4; j++)
                {
                    int px = x * 2 + (j & 1), py = y * 2 + (j >> 1);
                    worn += from[(py * wear.Height / (2 * N) * wear.Width + px * wear.Width / (2 * N)) * 3] / 4f;
                    strip += mask[(py * strips.Height / (2 * N) * strips.Width + px * strips.Width / (2 * N)) * 3] / 4f / 255;
                }
                // The wear is faint; a little more of it shows at his size.
                float k = 1 + ((float)(worn / usual) - 1) * 1.8f;
                for (int c = 0; c < 3; c++) rgb[(y * N + x) * 3 + c] = (byte)Math.Clamp((to[c] + (255 - to[c]) * strip * 0.45f) * k, 0, 255);
            }
        return Make(name, N, N, rgb);
    }
    /// A helicopter's skin: the paint, worn, and over it the vents, handles and rivets that its second picture has **[that both lie on the same corners is guessed]**.
    public string Panelled(Texture wear, Texture over, int slot)
    {
        var name = $"tfk_p_{over.Name.ToLowerInvariant()}_{slot}";
        if (made.ContainsKey(name)) return name;
        var (from, top, a, to) = (Pixels(wear), Pixels(over), Alpha(over), Slot(slot));
        const int N = 1024;
        var rgb = new byte[N * N * 3];
        double usual = 0;
        for (int i = 0; i < from.Length; i += 3 * 97) usual += from[i];
        usual /= (from.Length + 3 * 97 - 1) / (3 * 97);
        for (int y = 0; y < N; y++)
            for (int x = 0; x < N; x++)
            {
                int o = y * over.Height / N * over.Width + x * over.Width / N;
                float k = 1 + ((float)(from[(y * wear.Height / N * wear.Width + x * wear.Width / N) * 3] / usual) - 1) * 1.2f, s = a[o] / 255f;
                for (int c = 0; c < 3; c++) rgb[(y * N + x) * 3 + c] = (byte)Math.Clamp(to[c] * k * (1 - s) + top[o * 3 + c] * s, 0, 255);
            }
        return Make(name, N, N, rgb);
    }
    /// The number plate as GTA writes it: letters from its own font, where carcols.ymt puts them.
    public string Plate(Texture plate, Texture font, string text)
    {
        const string name = "tfk_plate";
        if (made.ContainsKey(name)) return name;
        const int W = 512, H = 256;
        var (from, a, rgb) = (Colours(plate), Alpha(font), new byte[W * H * 3]);
        const float left = 0.08f, top = 0.355f, right = 0.92f, bottom = 0.816f;
        text = text.PadRight(8)[..8];
        for (int y = 0; y < H; y++)
            for (int x = 0; x < W; x++)
            {
                int o = (y * W + x) * 3, s = (y * plate.Height / H * plate.Width + x * plate.Width / W) * 3;
                float u = ((x + 0.5f) / W - left) / (right - left) * 8, v = ((y + 0.5f) / H - top) / (bottom - top), ink = 0;
                if (u >= 0 && u < 8 && v >= 0 && v < 1 && text[(int)u] is var c && char.IsAsciiLetterOrDigit(c))
                {
                    int n = char.IsDigit(c) ? c - '0' : char.ToUpperInvariant(c) - 'A' + 10;
                    // The font holds distances to the letters' edges; smooth between its points.
                    float fx = (n % 16 + u % 1) * 16 - 0.5f, fy = (n / 16 + v) * 32 - 0.5f;
                    float At(int px, int py) => a[Math.Clamp(py, 0, font.Height - 1) * font.Width + Math.Clamp(px, 0, font.Width - 1)] / 255f;
                    int ix = (int)MathF.Floor(fx), iy = (int)MathF.Floor(fy); float tx = fx - ix, ty = fy - iy;
                    float d = (At(ix, iy) * (1 - tx) + At(ix + 1, iy) * tx) * (1 - ty) + (At(ix, iy + 1) * (1 - tx) + At(ix + 1, iy + 1) * tx) * ty;
                    ink = Math.Clamp((d - 0.475f) / 0.025f, 0, 1);
                }
                var letter = new byte[] { 0x0f, 0x23, 0x52 };
                for (int k = 0; k < 3; k++) rgb[o + k] = (byte)(from[s + k] * (1 - ink) + letter[k] * ink);
            }
        return Make(name, W, H, rgb);
    }
    /// A texture of the game's own, block for block.
    public string FromGame(Texture t, string usage)
    {
        var name = "tfk_g_" + t.Name.ToLowerInvariant();
        if (made.ContainsKey(name)) return name;
        var data = t.Data.FullData.ToArray();
        var format = t.Format.ToString();
        if (format == "D3DFMT_DXT5") for (int i = 0; i < data.Length; i += 16) for (int k = 0; k < 8; k++) data[i + k] = (byte)(k < 2 ? 255 : 0);
        else if (format != "D3DFMT_DXT1") throw new Exception($"{t.Name}: {format} is not handled");
        // Nothing on him is big enough for more than this.
        int w = t.Width, h = t.Height, levels = t.Levels, skip = 0, block = format == "D3DFMT_DXT1" ? 8 : 16;
        while (Math.Max(w, h) > 1024 && levels > 1) { skip += (w + 3) / 4 * ((h + 3) / 4) * block; w /= 2; h /= 2; levels--; }
        made[name] = (w, h, levels, format, usage, data[skip..]);
        return name;
    }
    public bool IsPaint(SharpDX.Vector3 c) => Painted(c) > 0.5f;
    // How much of a colour is his paint. The yellow: its hue between orange and yellow, strong, and not too dark.
    float Painted(SharpDX.Vector3 c)
    {
        float hi = MathF.Max(c.X, MathF.Max(c.Y, c.Z)), lo = MathF.Min(c.X, MathF.Min(c.Y, c.Z));
        static float Ramp(float v, float a, float b) => Math.Clamp((v - a) / (b - a), 0, 1);
        if (painted is { } w)
        {
            float d = MathF.Max(1e-4f, hi - lo), h = 60 * (hi == c.X ? (c.Y - c.Z) / d + 6 : hi == c.Y ? (c.Z - c.X) / d + 2 : (c.X - c.Y) / d + 4) % 360;
            return Ramp(h, w[0], w[1]) * (1 - Ramp(h, w[2], w[3])) * Ramp(d / MathF.Max(hi, 1e-4f), w[4], w[5]) * Ramp(hi, w[6], w[7]);
        }
        if (hi < 0.08f || hi != c.X) return 0;
        float hue = 60 * (c.Y - c.Z) / MathF.Max(1e-4f, hi - lo), strong = (hi - lo) / hi;
        return Ramp(hue, 12, 24) * (1 - Ramp(hue, 62, 72)) * Ramp(strong, 0.42f, 0.62f) * Ramp(hi, 0.14f, 0.3f);
    }
    readonly Dictionary<string, (int W, int H, byte[] Rgb)> pictures = new();
    /// The colour of a source texture at a place, 0 to 1.
    public SharpDX.Vector3 Colour(string name, SharpDX.Vector2 uv)
    {
        (int W, int H, byte[] Rgb) p;
        lock (pictures) if (!pictures.TryGetValue(name, out p)) { var s = Source(name); pictures[name] = p = (s.W, s.H, Decode(s.Format, s.Data, s.W, s.H)); }
        int x = (int)((uv.X - MathF.Floor(uv.X)) * p.W) % p.W, y = (int)((uv.Y - MathF.Floor(uv.Y)) * p.H) % p.H, o = (y * p.W + x) * 3;
        return new SharpDX.Vector3(p.Rgb[o], p.Rgb[o + 1], p.Rgb[o + 2]) / 255;
    }
    /// A texture as the pack has it.
    public (int W, int H, byte[] Rgb) Picture(string name)
    {
        if (!made.TryGetValue(name, out var t)) { var s = Source(name); return (s.W, s.H, Decode(s.Format, s.Data, s.W, s.H)); }
        if (t.Format != "D3DFMT_A8R8G8B8") return (t.W, t.H, Decode(t.Format == "D3DFMT_DXT1" ? 71 : 77, t.Data, t.W, t.H));
        var rgb = new byte[t.W * t.H * 3];
        for (int i = 0; i < t.W * t.H; i++) (rgb[i * 3], rgb[i * 3 + 1], rgb[i * 3 + 2]) = (t.Data[i * 4 + 2], t.Data[i * 4 + 1], t.Data[i * 4]);
        return (t.W, t.H, rgb);
    }
    static byte[] Decode(int format, ReadOnlySpan<byte> d, int w, int h)
    {
        int size = format is 71 or 72 ? 8 : 16, at = 0;
        var rgb = new byte[w * h * 3];
        var c = new int[4, 3];
        for (int by = 0; by < (h + 3) / 4; by++)
            for (int bx = 0; bx < (w + 3) / 4; bx++, at += size)
            {
                var b = d.Slice(at + size - 8, 8);
                int c0 = b[0] | b[1] << 8, c1 = b[2] | b[3] << 8;
                foreach (var (i, v) in new[] { (0, c0), (1, c1) }) { c[i, 0] = (v >> 11) * 255 / 31; c[i, 1] = (v >> 5 & 63) * 255 / 63; c[i, 2] = (v & 31) * 255 / 31; }
                for (int k = 0; k < 3; k++)
                {
                    bool four = size == 16 || c0 > c1;
                    c[2, k] = four ? (2 * c[0, k] + c[1, k]) / 3 : (c[0, k] + c[1, k]) / 2;
                    c[3, k] = four ? (c[0, k] + 2 * c[1, k]) / 3 : 0;
                }
                uint x = BitConverter.ToUInt32(b[4..]);
                for (int i = 0; i < 16; i++)
                {
                    int px = bx * 4 + (i & 3), py = by * 4 + (i >> 2);
                    if (px >= w || py >= h) continue;
                    for (int k = 0; k < 3; k++) rgb[(py * w + px) * 3 + k] = (byte)c[x >> 2 * i & 3, k];
                }
            }
        return rgb;
    }
    // His painted areas in the car's colour. Scratches, shadows and seams stay as light and dark; the rust's colour goes.
    bool Repaint(string name)
    {
        if (paint == null) return false;
        var (w, h, levels, format, data) = Source(name);
        var first = Decode(format, data, w, h);
        SharpDX.Vector3 At(byte[] rgb, int i) => new SharpDX.Vector3(rgb[i * 3], rgb[i * 3 + 1], rgb[i * 3 + 2]) / 255;
        static float Light(SharpDX.Vector3 c) => 0.3f * c.X + 0.59f * c.Y + 0.11f * c.Z;
        var lights = Enumerable.Range(0, w * h).Select(i => At(first, i)).Where(IsPaint).Select(Light).Order().ToArray();
        if (lights.Length < w * h / 100) return false;
        float usual = lights[lights.Length * 7 / 10];
        var all = new MemoryStream();
        int at = 0, size = format is 71 or 72 ? 8 : 16;
        var to = new SharpDX.Vector3(paint[0], paint[1], paint[2]) / 255;
        for (int l = 0; l < levels; l++)
        {
            int lw = Math.Max(1, w >> l), lh = Math.Max(1, h >> l), bytes = (lw + 3) / 4 * ((lh + 3) / 4) * size;
            var rgb = Decode(format, data.AsSpan(at, bytes), lw, lh);
            at += bytes;
            for (int i = 0; i < lw * lh; i++)
            {
                var c = At(rgb, i);
                float k = Painted(c);
                if (k > 0) c = SharpDX.Vector3.Lerp(c, to * Math.Clamp(MathF.Pow(Light(c) / usual, 0.8f), 0.2f, 1.12f), k);
                foreach (var v in new[] { c.Z, c.Y, c.X, 1 }) all.WriteByte((byte)Math.Clamp(v * 255 + 0.5f, 0, 255));
            }
        }
        made[name] = (w, h, levels, "D3DFMT_A8R8G8B8", "DIFFUSE", all.ToArray());
        return true;
    }

    (int W, int H, int Levels, int Format, byte[] Data) Source(string name)
    {
        var t = list.GetProperty(name);
        int I(string k) => t.GetProperty(k).GetInt32();
        return (I("width"), I("height"), I("mips"), I("format"), File.ReadAllBytes(Path.Combine(folder, name + ".bin")));
    }

    // Colour and highlight maps keep their stored blocks. Their alpha is not see-through there, so it becomes solid.
    string Blocks(string name, string usage)
    {
        if (made.ContainsKey(name) || (usage == "DIFFUSE" && Repaint(name))) return name;
        var (w, h, levels, format, data) = Source(name);
        string kind = format switch { 71 or 72 => "D3DFMT_DXT1", 74 or 75 => "D3DFMT_DXT3", 77 or 78 => "D3DFMT_DXT5", _ => throw new Exception($"{name}: format {format} is not handled") };
        if (kind != "D3DFMT_DXT1")
            for (int i = 0; i < data.Length; i += 16)
                for (int k = 0; k < 8; k++) data[i + k] = (byte)(kind == "D3DFMT_DXT3" || k < 2 ? 255 : 0);
        else Opaque(data);
        made[name] = (w, h, levels, kind, usage, data);
        return name;
    }

    // DXT1 blocks whose first colour is not the larger one can hold see-through pixels; the game's own maps say they
    // are colour only. Swapped ends with swapped indices give the same colours without that mode; see-through pixels take the darker end.
    static void Opaque(byte[] d)
    {
        for (int i = 0; i < d.Length; i += 8)
        {
            int a = d[i] | d[i + 1] << 8, b = d[i + 2] | d[i + 3] << 8;
            if (a > b) continue;
            uint x = BitConverter.ToUInt32(d, i + 4), y = 0;
            for (int k = 0; k < 16; k++)
            {
                uint c = x >> 2 * k & 3;
                // Three-colour mode: 0 and 1 are the ends, 2 the middle, 3 black. Four-colour mode has thirds.
                y |= (c switch { 0 => 1u, 1 => 0u, 2 => 2u, _ => 1u }) << 2 * k;
            }
            if (a == b) y = 0;
            (d[i], d[i + 1], d[i + 2], d[i + 3]) = (d[i + 2], d[i + 3], d[i], d[i + 1]);
            BitConverter.GetBytes(y).CopyTo(d, i + 4);
        }
    }

    // The source has x in alpha, y in green, z in blue, and signs per material; GTA has x, y, z in red, green, blue.
    string Normal(string name, float sx, float sy)
    {
        var result = name + (sx < 0 ? "n" : "p") + (sy < 0 ? "n" : "p");
        if (made.ContainsKey(result)) return result;
        var (w, h, levels, format, data) = Source(name);
        if (format is not (77 or 78)) throw new Exception($"{name}: a normal map in format {format}");
        var all = new MemoryStream();
        int at = 0;
        for (int l = 0; l < levels; l++)
        {
            int lw = Math.Max(1, w >> l), lh = Math.Max(1, h >> l), bw = (lw + 3) / 4, bh = (lh + 3) / 4;
            var pixels = new byte[lw * lh * 4];
            for (int by = 0; by < bh; by++)
                for (int bx = 0; bx < bw; bx++, at += 16)
                    Block(data.AsSpan(at, 16), (x, y, r, g, b, a) =>
                    {
                        x += bx * 4; y += by * 4;
                        if (x >= lw || y >= lh) return;
                        int o = (y * lw + x) * 4;
                        pixels[o] = b;
                        pixels[o + 1] = sy < 0 ? (byte)(255 - g) : g;
                        pixels[o + 2] = sx < 0 ? (byte)(255 - a) : a;
                        pixels[o + 3] = 255;
                    });
            all.Write(pixels);
        }
        made[result] = (w, h, levels, "D3DFMT_A8R8G8B8", "NORMAL", all.ToArray());
        return result;
    }

    delegate void Pixel(int x, int y, byte r, byte g, byte b, byte a);
    static void Block(ReadOnlySpan<byte> d, Pixel put)
    {
        Span<int> alpha = stackalloc int[8];
        alpha[0] = d[0]; alpha[1] = d[1];
        for (int i = 2; i < 8; i++)
            alpha[i] = d[0] > d[1] ? ((8 - i) * d[0] + (i - 1) * d[1]) / 7 : i < 6 ? ((6 - i) * d[0] + (i - 1) * d[1]) / 5 : i == 6 ? 0 : 255;
        ulong ai = 0;
        for (int i = 0; i < 6; i++) ai |= (ulong)d[2 + i] << 8 * i;
        int c0 = d[8] | d[9] << 8, c1 = d[10] | d[11] << 8;
        static (int R, int G, int B) Open(int c) => ((c >> 11) * 255 / 31, (c >> 5 & 63) * 255 / 63, (c & 31) * 255 / 31);
        var (p, q) = (Open(c0), Open(c1));
        uint ci = BitConverter.ToUInt32(d[12..]);
        for (int i = 0; i < 16; i++)
        {
            int k = (int)(ci >> 2 * i & 3), wp = k switch { 0 => 3, 1 => 0, 2 => 2, _ => 1 };
            byte Mix(int a, int b) => (byte)((a * wp + b * (3 - wp)) / 3);
            put(i & 3, i >> 2, Mix(p.R, q.R), Mix(p.G, q.G), Mix(p.B, q.B), (byte)alpha[(int)(ai >> 3 * i & 7)]);
        }
    }

    // The gen9 normal_spec block as the game's own props have it. Metal: a strong, fairly tight highlight.
    public string Shader(JsonElement part)
    {
        string S(string k) => part.GetProperty(k).GetString()!;
        var p = part.GetProperty("params").EnumerateArray().Select(v => v.EnumerateArray().Select(x => x.GetSingle()).ToArray()).ToArray();
        if (S("base") == "") throw new Exception($"{S("name")} has no colour map");
        bool flat = S("normal") == "" || part.GetProperty("tangents").EnumerateArray().Take(3).All(x => x.GetSingle() == 0);
        var normal = flat ? Flat : Normal(S("normal"), p[7][1], p[7][2]);
        return Text(Blocks(S("base"), "DIFFUSE"), normal, S("specular") == "" ? Dull : Blocks(S("specular"), "SPECULAR"), Math.Clamp(p[5][0] * 4, 20, 250), Math.Clamp(p[5][1], 0.3f, 1.2f), flat ? 0 : p[7][0]);
    }
    /// The same for a material of GTA's car.
    public string Shader(Look l)
    {
        foreach (var t in new[] { l.Base, l.Spec }) Plain(t);
        return Text(l.Base, l.Normal, l.Spec, l.Falloff, l.Shine, l.Normal == Flat ? 0 : l.Bump);
    }
    static string Text(string diffuse, string normal, string specular, float falloff, float shine, float bump)
    {
        string F(float v) => v.ToString("R", CultureInfo.InvariantCulture);
        string Map(string sampler, string texture) => $"     <Item name=\"{sampler}\" type=\"Texture\">\n      <Name>{texture}</Name>\n     </Item>\n";
        string Vector(string name, float x, float y = 0, float z = 0) => $"     <Item name=\"{name}\" type=\"Vector\" x=\"{F(x)}\" y=\"{F(y)}\" z=\"{F(z)}\" w=\"0\" />\n";
        return "   <Item>\n    <Name>normal_spec</Name>\n    <FileName>hash_14A780FD</FileName>\n    <RenderBucket value=\"0\" />\n    <Parameters>\n"
            + Map("DiffuseSampler", diffuse) + "     <Item name=\"2391072543\" type=\"Texture\" />\n"
            + Map("BumpSampler", normal) + Map("SpecSampler", specular)
            + Vector("specularFresnel", 0.9f) + Vector("specularFalloffMult", falloff) + Vector("specularIntensityMult", shine)
            + Vector("specMapIntMask", 1) + Vector("bumpiness", bump) + Vector("wetnessMultiplier", 0.055f) + Vector("useTessellation", 0) + Vector("HardAlphaBlend", 1)
            + "    </Parameters>\n   </Item>\n";
    }

    // Usage words as the game's own textures carry them (surveyed: PartPack --survey).
    static uint Usage(string usage) => usage switch { "NORMAL" => 0x800216u, "SPECULAR" => 0x800217u, _ => 0x800214u };

    public byte[] Dictionary()
    {
        var work = Path.Combine(Path.GetTempPath(), "tf-part-pack-" + Environment.ProcessId);
        Directory.CreateDirectory(work);
        try
        {
            var xml = new StringBuilder("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<TextureDictionary>\n");
            foreach (var (name, t) in made)
            {
                File.WriteAllBytes(Path.Combine(work, name + ".dds"), Dds(t.W, t.H, t.Levels, t.Format, t.Data));
                xml.Append($"  <Item>\n   <Name>{name}</Name>\n   <Unk32 value=\"0\" />\n   <Usage>{t.Usage}</Usage>\n   <UsageFlags>0</UsageFlags>\n   <ExtraFlags value=\"0\" />\n   <Width value=\"{t.W}\" />\n   <Height value=\"{t.H}\" />\n   <MipLevels value=\"{t.Levels}\" />\n   <Format>{t.Format}</Format>\n   <FileName>{name}.dds</FileName>\n  </Item>\n");
            }
            var ytd = XmlYtd.GetYtd(xml.Append("</TextureDictionary>\n").ToString(), work);
            ytd.TextureDict.EnsureGen9();
            foreach (var t in ytd.TextureDict.Textures.data_items)
            {
                t.G9_Unknown_23h = (byte)(t.Format == TextureFormat.D3DFMT_A8R8G8B8 ? 0 : 0x28);
                t.G9_UsageData = Usage(made[t.Name].Usage);
            }
            var data = ResourceBuilder.Build(ytd.TextureDict, 5, true, true);
            var check = new YtdFile();
            check.Load(data);
            var back = check.TextureDict.Textures.data_items;
            if (back.Length != made.Count) throw new Exception("The texture dictionary lost textures");
            foreach (var t in back)
            {
                var m = made[t.Name];
                if (t.Width != m.W || t.Height != m.H || t.Levels != m.Levels || t.G9_UsageData != Usage(m.Usage) || t.Data?.FullData == null) throw new Exception($"{t.Name} did not survive");
            }
            return data;
        }
        finally { System.IO.Directory.Delete(work, true); }
    }

    static byte[] Dds(int w, int h, int levels, string format, byte[] data)
    {
        uint dxgi = format switch { "D3DFMT_DXT1" => 71, "D3DFMT_DXT3" => 74, "D3DFMT_DXT5" => 77, _ => 87 };
        bool blocks = dxgi != 87;
        var ms = new MemoryStream();
        var bw = new BinaryWriter(ms);
        void W(params uint[] v) { foreach (var x in v) bw.Write(x); }
        W(0x20534444, 124, 0x1u | 0x2 | 0x4 | 0x1000 | 0x20000 | (blocks ? 0x80000u : 8), (uint)h, (uint)w);
        W(blocks ? (uint)((w + 3) / 4 * ((h + 3) / 4) * (dxgi == 71 ? 8 : 16)) : (uint)w * 4, 0, (uint)levels);
        W(new uint[11]);
        W(32, 4, 0x30315844, 0, 0, 0, 0, 0, 0x1000 | 0x400000 | 8, 0, 0, 0, 0);
        W(dxgi, 3, 0, 1, 0);
        bw.Write(data);
        bw.Flush();
        return ms.ToArray();
    }
}
