using System.Text.Json;
using RealmBridge;

// Contract with caller (Rust):
//   - Always exactly ONE JSON object in stdout, regardless of outcome.
//   - Process return code: 0 = success:true, 1 = success:false (see "error" field).
//   - Non-JSON output (stack traces, etc.) NEVER goes to stdout, only to stderr.
//   - Strictly read-only access to client.realm; skin import is performed via .osk launch.
//
// Commands:
//   realm-bridge dump-skins --db <path/to/client.realm>

var jsonOptions = new JsonSerializerOptions
{
    WriteIndented = false,
    PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
};

try
{
    if (args.Length == 0)
        return Fail("missing command. Expected 'dump-skins'.");

    string command = args[0];
    var options = ParseOptions(args.AsSpan(1).ToArray());

    switch (command)
    {
        case "dump-skins":
        {
            string db = RequireOption(options, "db");
            var skins = RealmOperations.DumpSkins(db);
            return Succeed(skins);
        }

        default:
            return Fail($"unknown command '{command}'");
    }
}
catch (Exception ex)
{
    // Full stack trace only goes to stderr for human inspection
    Console.Error.WriteLine(ex);
    return Fail(ex.Message);
}

int Succeed(object data)
{
    var result = new BridgeResult { Success = true, Data = data };
    Console.WriteLine(JsonSerializer.Serialize(result, jsonOptions));
    return 0;
}

int Fail(string message)
{
    var result = new BridgeResult { Success = false, Error = message };
    Console.WriteLine(JsonSerializer.Serialize(result, jsonOptions));
    return 1;
}

Dictionary<string, string> ParseOptions(string[] rest)
{
    var map = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
    for (int i = 0; i < rest.Length - 1; i++)
    {
        if (rest[i].StartsWith("--", StringComparison.Ordinal))
        {
            string key = rest[i][2..];
            map[key] = rest[i + 1];
            i++;
        }
    }
    return map;
}

string RequireOption(Dictionary<string, string> options, string key)
{
    if (!options.TryGetValue(key, out var value) || string.IsNullOrWhiteSpace(value))
        throw new InvalidOperationException($"missing required option --{key}");
    return value;
}
