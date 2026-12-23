using CodeWalker.GameFiles;
using SharpDX;

static class CollisionAssetTests
{
    public static void Run(string output)
    {
        Directory.CreateDirectory(output);
        Matrix[] transforms = [Matrix.Identity, Matrix.Translation(0,0,0.27f),
            Matrix.RotationZ(1.2f), Matrix.RotationX(0.6f)*Matrix.Translation(3,-2,1),
            Matrix.Scaling(-1,1,1)*Matrix.RotationY(0.4f)];
        var parent=Matrix.RotationZ(-0.7f)*Matrix.Translation(100,-200,30);
        for(int i=0;i<transforms.Length;i++) {
            var geometry=new BoundGeometry {
                Transform=transforms[i], CenterGeom=new Vector3(0.1f,0.2f,0.3f),
                Vertices=[Vector3.Zero,Vector3.UnitX,Vector3.UnitY],
                Polygons=[new BoundPolygonTriangle {triIndex1=0,triIndex2=1,triIndex3=2}]
            };
            var root=new BoundComposite {
                Transform=parent,
                Children=new ResourcePointerArray64<Bounds> {data_items=[geometry]}
            };
            var file=Path.Combine(output,$"transform-{i}.gcol");
            var result=CollisionAsset.Write(file,root);
            if(result.Leaves!=1 || result.Vertices!=3 || result.Polygons!=1 || result.Unsupported.Length!=0)
                throw new Exception("Unexpected geometry export shape.");
            using var reader=new BinaryReader(File.OpenRead(file));
            if(!reader.ReadBytes(8).SequenceEqual("GSCOL001"u8.ToArray()) || reader.ReadInt32()!=1)
                throw new Exception("Unexpected export header.");
            var transform=new Matrix(Enumerable.Range(0,16).Select(_=>reader.ReadSingle()).ToArray());
            reader.ReadUInt32(); reader.ReadUInt32();
            if(reader.ReadInt32()!=3 || reader.ReadInt32()!=1) throw new Exception("Bad vertex counts.");
            for(int v=0;v<3;v++) {
                var local=new Vector3(reader.ReadSingle(),reader.ReadSingle(),reader.ReadSingle());
                if(Vector3.Distance(local,geometry.Vertices[v]+geometry.CenterGeom)>1e-6f)
                    throw new Exception("Exporter applied a child transform to local vertices.");
                var world=Vector3.TransformCoordinate(local,transform);
                var expected=Vector3.TransformCoordinate(geometry.GetVertexPos(v),parent);
                if(Vector3.Distance(world,expected)>0.0001f)
                    throw new Exception("Composite hierarchy was not applied exactly once.");
            }
        }
        Console.WriteLine("PASS: five identity/translated/rotated/reflected nested geometry export cases.");
    }
}
