# Moving over from 2.x

3.0 shares 2.x's profile (`%APPDATA%/app.ciel.haze`) and its six JSON files, so most of 2.x carries over by itself: settings, playback, the desktop, extension, addons and Ciel Connect files. Ciel Connect now keeps 2.x's shape in `ciel-connect.json`, so phones 2.x paired stay paired. What 2.x kept in its browser (localStorage and IndexedDB) only 2.x can read. Ciel 2.1.0 writes that out, and 3.0 carries it in.

## The export: `<profile>/migration/migration.json`

2.1.0 writes it 15 s after opening and every ten minutes after (`app/src/migration/exportForCiel3.ts`, saved by `desktop/src/migration.ts`). Each write replaces the whole file, through a `.tmp` file and a rename.

| Field | What it holds |
|---|---|
| `version` | `1`. |
| `app` | The version that wrote it, `"2.1.0"`. |
| `exportedAt` | Milliseconds since 1970. 3.0 carries in an export whose time it hasn't seen. |
| `localStorage` | Every localStorage key and its text, as 2.x stored it. |
| `replay` | The `ciel-replay` IndexedDB sessions, in `ReplaySession`'s shape (the same as 3.0's `replay::Session`). |
| `localMusic` | `[{ name, file }]`, one for each song added to 2.x's Local Music. `name` is the file name it was added as. `file` is `local/<id>.<ext>`, relative to the migration folder. |

The songs themselves are written to `migration/local/`, once each. A file name is limited to `[A-Za-z0-9._-]` and may not start with a dot. Anything else is skipped.

## What 3.0 does with it (`ciel-core/src/migration.rs`)

When Ciel opens:

- **Settings.** The localStorage keys are mapped to `settings.json` (`look`, `player`, `lyrics`, `radioStations`, `audioLab`, `downloads`, `apple`, `discord`, `presenceId`, `partyDeviceId` and the Automix warning). A key 3.0 already has is left as it is.
- **Replay.** Sessions are added to `replay.jsonl`, skipping any id it already holds.
- **Local Music.** The songs are copied to `Music/Ciel/From Ciel 2`, and that folder is added to Local Music. A song already there is skipped, and so is a path that leaves the folder.
- **Done marker.** The export's `exportedAt` is kept as `migratedFrom2x`, and a toast says how much came over.

The export and 2.x's own data are never changed.

If 2.x was used here (the profile has `Local Storage`) but there is no export, Ciel offers 2.1.0 once (`migrationOffered`).

Not carried over: `ciel:downloaded-tracks` and `ciel:downloaded-meta` (3.0 reads downloads from the folder), `ciel:party` (server and nickname), and `app.ciel.haze:feed-countries:v1`. 3.0 has no place for these yet.
