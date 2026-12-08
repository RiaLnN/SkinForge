using Realms;

namespace RealmBridge;

/// <summary>
/// Read-only Realm operations using the Dynamic API (IsDynamic = true, IsReadOnly = true).
/// We never mutate client.realm directly; skin import happens strictly via .osk files.
/// </summary>
internal static class RealmOperations
{
    private const string SkinClass = "Skin";

    public static RealmConfiguration OpenReadOnlyConfig(string dbPath)
    {
        if (!File.Exists(dbPath))
            throw new FileNotFoundException($"realm file not found: {dbPath}");

        return new RealmConfiguration(dbPath)
        {
            IsDynamic = true,
            IsReadOnly = true,
        };
    }

    public static List<SkinDto> DumpSkins(string dbPath)
    {
        using var realm = Realm.GetInstance(OpenReadOnlyConfig(dbPath));

        var result = new List<SkinDto>();

        foreach (dynamic skin in realm.DynamicApi.All(SkinClass))
        {
            var dto = new SkinDto
            {
                Id = skin.ID is null ? string.Empty : skin.ID.ToString(),
                Name = (string?)skin.Name ?? string.Empty,
                Creator = (string?)skin.Creator ?? string.Empty,
                Protected = skin.Protected is bool isProtected && isProtected,
                InstantiationInfo = (string?)skin.InstantiationInfo ?? string.Empty,
                Hash = (string?)skin.Hash ?? string.Empty,
                DeletePending = skin.DeletePending is bool deletePending && deletePending,
            };

            if (skin.Files is not null)
            {
                foreach (dynamic usage in skin.Files)
                {
                    if (usage is null || usage.File is null)
                        continue;

                    string filename = (string?)usage.Filename ?? string.Empty;
                    string fileHash = (string?)usage.File.Hash ?? string.Empty;
                    if (string.IsNullOrEmpty(filename) || string.IsNullOrEmpty(fileHash))
                        continue;

                    dto.Files.Add(new SkinFileDto
                    {
                        Filename = filename,
                        FileHash = fileHash,
                    });
                }
            }

            result.Add(dto);
        }

        return result;
    }
}
