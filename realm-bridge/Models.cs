using System.Text.Json.Serialization;

namespace RealmBridge;

// ---------- Output of dump-skins command ----------

internal sealed class SkinDto
{
    [JsonPropertyName("id")]
    public string Id { get; set; } = string.Empty;

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("creator")]
    public string Creator { get; set; } = string.Empty;

    [JsonPropertyName("protected")]
    public bool Protected { get; set; }

    [JsonPropertyName("instantiation_info")]
    public string InstantiationInfo { get; set; } = string.Empty;

    [JsonPropertyName("hash")]
    public string Hash { get; set; } = string.Empty;

    [JsonPropertyName("delete_pending")]
    public bool DeletePending { get; set; }

    [JsonPropertyName("files")]
    public List<SkinFileDto> Files { get; set; } = new();
}

internal sealed class SkinFileDto
{
    [JsonPropertyName("filename")]
    public string Filename { get; set; } = string.Empty;

    [JsonPropertyName("file_hash")]
    public string FileHash { get; set; } = string.Empty;
}

// ---------- Common response envelope ----------

internal sealed class BridgeResult
{
    [JsonPropertyName("success")]
    public bool Success { get; set; }

    [JsonPropertyName("error")]
    public string? Error { get; set; }

    [JsonPropertyName("data")]
    public object? Data { get; set; }
}
