// Reads the collision of GTA's map from the installed game into a folder tf-host can read (GSCOL001). Never writes to the game.
using System.Diagnostics;
using System.Text.Json;
using CodeWalker.GameFiles;
using CodeWalker.World;
using SharpDX;

if (args.Length == 2 && args[0] == "--self-test") {
    CollisionAssetTests.Run(Path.GetFullPath(args[1]));
    return;
}
if (args.Length < 2)
    throw new ArgumentException("WorldExport <GTA-root> <output-directory> [--inventory] [--dlc patchday2ng]");
string game = Path.GetFullPath(args[0]).TrimEnd(Path.DirectorySeparatorChar);
string output = Path.GetFullPath(args[1]);
if (output.TrimEnd(Path.DirectorySeparatorChar).Equals(game,StringComparison.OrdinalIgnoreCase)
    || output.StartsWith(game + Path.DirectorySeparatorChar, StringComparison.OrdinalIgnoreCase))
    throw new ArgumentException("Export must be outside the game installation.");
Directory.CreateDirectory(output);
string dlc = "patchday2ng";
int dlcAt = Array.IndexOf(args, "--dlc");
if (dlcAt >= 0) dlc = args[dlcAt + 1];
var clock = Stopwatch.StartNew();
using var errors = new StreamWriter(Path.Combine(output, "errors.txt"), false) { AutoFlush = true };
int errorCount = 0;
// CodeWalker names every one of some thousand archives.
void Status(string message) { if (!message.StartsWith("Scanning ")) Console.WriteLine($"[{clock.Elapsed.TotalSeconds:F1}s] {message}"); }
void Error(string message) { errorCount++; errors.WriteLine(message); }
Status("Opening installed Enhanced archives, read only");
GTA5Keys.LoadFromPath(game, true);
var cache = new GameFileCache(512L * 1024 * 1024, 10, game, true, dlc, false, "mods")
{
    LoadVehicles = false, LoadPeds = false, LoadAudio = false,
    BuildExtendedJenkIndex = false, LoadArchetypes = true
};
cache.Init(Status, Error);
if (!cache.IsInited || cache.YbnDict.Count == 0 || cache.YmapDict.Count == 0 || errorCount != 0)
    throw new InvalidDataException($"Archive index incomplete: errors={errorCount}; see errors.txt");
BoundsMaterialTypes.Init(cache);
File.WriteAllText(Path.Combine(output,"materials.json"),JsonSerializer.Serialize(
    BoundsMaterialTypes.Materials.Select((m,i)=>new {id=i,name=m.Name,friction=m.Friction,elasticity=m.Elasticity,
        density=m.Density,softness=m.Softness,filter=m.Filter}),new JsonSerializerOptions{WriteIndented=true}));
Status("Building world placement and collision indexes");
var world = new Space();
world.Init(cache, Status);
var min = new Vector3(-20000);
var max = new Vector3(20000);
var exterior = world.BoundsStore.GetItems(ref min, ref max);
var inventory = new {
    schema=1, source="CodeWalker 485d56bec00262ed7fa472261cce7bbc6202b96e",
    gameVersion=FileVersionInfo.GetVersionInfo(Path.Combine(game,"GTA5_Enhanced.exe")).FileVersion,
    dlc=cache.SelectedDlc, readOnly=true, sourceArchiveCount=cache.AllRpfs.Count,
    ybns=cache.YbnDict.Count, ymaps=cache.YmapDict.Count, archetypeFiles=cache.YtypDict.Count,
    exteriorBounds=exterior.Select(b=>new { hash=(uint)b.Name, layer=b.Layer,
        min=new[]{b.Min.X,b.Min.Y,b.Min.Z}, max=new[]{b.Max.X,b.Max.Y,b.Max.Z},
        path=cache.GetYbnEntry((uint)b.Name)?.Path }).ToArray(),
    errors=errorCount, elapsedSeconds=clock.Elapsed.TotalSeconds
};
File.WriteAllText(Path.Combine(output,"inventory.json"),JsonSerializer.Serialize(inventory,new JsonSerializerOptions{WriteIndented=true}));
Status($"Indexed {cache.YbnDict.Count} collision assets, {cache.YmapDict.Count} maps, {exterior.Count} exterior bounds; errors={errorCount}");
if (!args.Contains("--inventory")) new SceneExport(cache,output,Status).Run(exterior);
