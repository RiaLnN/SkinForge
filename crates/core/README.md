# skinforge-core

Core logic and CLI for **SkinForge** — read-only osu!lazer / osu!stable skin inspection and universal `.osk` mixing engine.

## Features

- **Path Detection (`paths.rs`)**: Automatic cross-platform detection of osu!lazer (`client.realm` + `files/`) and osu!stable (`Skins/`) directories on Windows, macOS, and Linux (including Flatpak & Wine).
- **Read-Only Realm Bridge Wrapper (`bridge.rs`)**: Safe read-only interface for the C# dynamic Realm bridge (`dump-skins` with `IsReadOnly = true`). Never mutates `client.realm` directly, so osu! can stay running.
- **Universal `.osk` Export & Launcher (`mixer.rs`)**: Packages mixed skins from osu!lazer, osu!stable, and custom files into `.osk` archives and launches them in osu!lazer or osu!stable for native import.
- **Content-Addressed Storage (`storage.rs`)**: Streaming SHA-256 hashing and storage utilities matching osu!lazer's `files/<h0>/<h0h1>/<hash>` layout.
- **`skin.ini` Parser & Serializer (`skin_ini.rs`)**: Reads, modifies, and merges `[General]`, `[Colours]`, and `[Fonts]` configuration sections while preserving `[Mania]` sections.
- **Component Classification (`categorize.rs`)**: Maps skin files and sprites to canonical slots across Cursor, Gameplay, HUD, Interface, and Audio categories.
