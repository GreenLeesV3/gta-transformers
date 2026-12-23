using CodeWalker.GameFiles;
using SharpDX;

// A private interchange file, not a GTA resource. Row-vector matrices are
// serialized in row order, which is column order for the Rust column-vector API.
static class CollisionAsset
{
    public sealed record Result(int Leaves, int Vertices, int Polygons, string[] Unsupported);
    sealed record Leaf(Matrix Transform, uint Flags1, uint Flags2, Vector3[] Vertices, byte[][] Polygons, BoundMaterial_s[] Materials);

    public static Result Write(string path, Bounds root)
    {
        var leaves = new List<Leaf>();
        var unsupported = new HashSet<string>();
        Visit(root, Matrix.Identity, leaves, unsupported, 0);
        using (var stream = new FileStream(path + ".partial", FileMode.Create, FileAccess.Write))
        using (var writer = new BinaryWriter(stream))
        {
            writer.Write("GSCOL001"u8);
            writer.Write(leaves.Count);
            foreach (var leaf in leaves)
            {
                foreach (float f in leaf.Transform.ToArray()) writer.Write(f);
                writer.Write(leaf.Flags1); writer.Write(leaf.Flags2);
                writer.Write(leaf.Vertices.Length); writer.Write(leaf.Polygons.Length);
                foreach (var p in leaf.Vertices) { writer.Write(p.X); writer.Write(p.Y); writer.Write(p.Z); }
                for (int i=0;i<leaf.Polygons.Length;i++)
                {
                    writer.Write(leaf.Polygons[i]);
                    writer.Write(leaf.Materials[i].Data1); writer.Write(leaf.Materials[i].Data2);
                }
            }
        }
        File.Move(path + ".partial", path, true);
        return new(leaves.Count, leaves.Sum(l=>l.Vertices.Length), leaves.Sum(l=>l.Polygons.Length), unsupported.Order().ToArray());
    }

    static void Visit(Bounds bound, Matrix parent, List<Leaf> leaves, HashSet<string> unsupported, int depth)
    {
        if (depth > 32) throw new InvalidDataException("Composite nesting limit");
        var transform = bound.Transform * parent;
        if (transform.ToArray().Any(f=>!float.IsFinite(f))) throw new InvalidDataException("Non-finite bound transform");
        if (bound is BoundComposite composite)
        {
            foreach (var child in composite.Children?.data_items ?? [])
                if (child != null) Visit(child, transform, leaves, unsupported, depth+1);
            return;
        }
        Vector3[] vertices;
        byte[][] polygons;
        BoundMaterial_s[] materials;
        if (bound is BoundGeometry geometry)
        {
            // GetVertexPos already applies this child's Transform. Store local
            // vertices here: the serialized matrix applies the hierarchy once.
            vertices = (geometry.Vertices ?? []).Select(v => v + geometry.CenterGeom).ToArray();
            polygons = (geometry.Polygons ?? []).Select(p=> {
                using var buffer = new MemoryStream(); using var writer = new BinaryWriter(buffer);
                p.Write(writer);
                var bytes = buffer.ToArray();
                if (bytes.Length != 16) throw new InvalidDataException("Unexpected polygon size");
                // CodeWalker strips the tag while reading a polygon. Its own
                // resource writer restores it outside BoundPolygon.Write.
                bytes[0]=(byte)((bytes[0]&0xF8)|((byte)p.Type&7));
                return bytes;
            }).ToArray();
            materials = Enumerable.Range(0, polygons.Length).Select(geometry.GetMaterial).ToArray();
        }
        else
        {
            byte[] poly = new byte[16];
            using var writer = new BinaryWriter(new MemoryStream(poly, true));
            var center = bound.SphereCenter;
            float radius;
            switch (bound)
            {
                case BoundBox:
                    var lo=bound.BoxMin; var hi=bound.BoxMax;
                    vertices=[lo,new(lo.X,hi.Y,hi.Z),new(hi.X,hi.Y,lo.Z),new(hi.X,lo.Y,hi.Z)];
                    writer.Write(3u); for(ushort i=0;i<4;i++) writer.Write(i);
                    break;
                case BoundSphere:
                    vertices=[center];
                    writer.Write((ushort)1); writer.Write((ushort)0); writer.Write(bound.SphereRadius);
                    break;
                case BoundCapsule:
                    var half = new Vector3(0, Math.Max(0,bound.SphereRadius-bound.Margin),0);
                    vertices=[center-half,center+half]; radius=bound.Margin;
                    writer.Write((ushort)2); writer.Write((ushort)0); writer.Write(radius); writer.Write((ushort)1);
                    break;
                case BoundCylinder:
                    var extent=bound.BoxMax-bound.BoxMin;
                    half=new Vector3(0,Math.Abs(extent.Y)*0.5f,0);
                    vertices=[center-half,center+half]; radius=Math.Abs(extent.X)*0.5f;
                    writer.Write((ushort)4); writer.Write((ushort)0); writer.Write(radius); writer.Write((ushort)1);
                    break;
                case BoundDisc:
                    half=new Vector3(bound.Margin,0,0);
                    vertices=[center-half,center+half]; radius=bound.SphereRadius;
                    writer.Write((ushort)4); writer.Write((ushort)0); writer.Write(radius); writer.Write((ushort)1);
                    break;
                default:
                    unsupported.Add(bound.GetType().Name); return;
            }
            polygons=[poly]; materials=[new BoundMaterial_s {Type=bound.MaterialIndex}];
        }
        if (vertices.Any(p=>!float.IsFinite(p.X)||!float.IsFinite(p.Y)||!float.IsFinite(p.Z)))
            throw new InvalidDataException("Non-finite collision vertex");
        leaves.Add(new(transform,(uint)bound.CompositeFlags1.Flags1,(uint)bound.CompositeFlags1.Flags2,vertices,polygons,materials));
    }
}
