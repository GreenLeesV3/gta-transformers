// Turns a character's exported parts (tf-export) into a GTA V Enhanced add-on pack. Never writes to the game.
if (args.Length >= 4 && args[0] == "--survey") Survey.Shaders(Path.GetFullPath(args[1]), args[3..], Path.GetFullPath(args[2]));
else if (args.Length == 3 && args[0] == "--dlclist") Survey.DlcList(Path.GetFullPath(args[1]), Path.GetFullPath(args[2]));
else if (args.Length == 3 && args[0] == "--car") new GameCar(Survey.OpenGame(Path.GetFullPath(args[1])), args[2]).Describe();
else if (args.Length >= 4 && args[0] == "--cars") Cars.Compare(Path.GetFullPath(args[1]), Path.GetFullPath(args[2]), args[3..]);
else if (args.Length >= 4 && args[0] == "--build")
{
    // Optional, last: --car <gta root> <model> <paint r,g,b> <stripes r,g,b> <folder of kits>
    int k = Array.IndexOf(args, "--car");
    var folders = args[3..(k < 0 ? args.Length : k)].Select(Path.GetFullPath).ToArray();
    if (k < 0) Build.Run(Path.GetFullPath(args[1]), Path.GetFullPath(args[2]), folders);
    else Build.Run(Path.GetFullPath(args[1]), Path.GetFullPath(args[2]), folders, Path.GetFullPath(args[k + 1]), args[k + 2], args[k + 3].Split(',').Select(byte.Parse).ToArray(), args[k + 4].Split(',').Select(byte.Parse).ToArray(), Path.GetFullPath(args[k + 5]));
}
else
{
    Console.Error.WriteLine("usage: PartPack --build <output> <dlclist.xml> <export folder>... | --dlclist <gta root> <out.xml> | --survey <gta root> <output> <shader>...");
    Environment.Exit(2);
}
