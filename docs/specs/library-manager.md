# Library Manager ("ND Manager", Portuguese name "Gerenciador ND")

Offline sound library manager for Nord Stage 4 backups. It works without the instrument: it
never talks USB, it only reads and writes archive files. Crate `crates/nord-manager`, binary
`nord-manager`. Code, texts and tests are in English; only the product's Portuguese name is kept as an alias.

Structure: `library` (open archives, list programs and sounds), `plan` (pending bank edits), `save`, `bundle`, `error` (`ManagerError`, one typed error with the file or entry involved), and `ui` (egui window, feature `app`: `mod` state and file opening, `top_bar`, `libraries`, `banks`, `jobs` for the background save / export, `text` for messages). `main.rs` only builds the window. A `.ns4p` that cannot be read or parsed is left out and counted in `Library::skipped_programs`, which the window reports.

## 1. Inputs

| File | Role |
|---|---|
| `.ns4b` | The first one opened is the **base**: its banks are the ones being organized |
| `.ns4pbundle` and the other Nord bundles (`.ns3fb`, `.np4pbundle`, ...) | Sources: their programs can be placed into the base; their pianos and samples come along |

All are `ZIP_STORED` PKZIP archives ([cbin-and-presets.md](cbin-and-presets.md) sections 2, 2.3). `library.rs` lists every `.ns4p` with its header slot and resolves the pianos (`.npno`) and samples (`.nsmp4`) it uses through the name hashes in the program (`piano.layer_*.name_hash`, synth layers in Sample mode `sample_id`; section 4.1), exactly as the emulator does.

## 2. Operations (`plan.rs`)

The base banks (`A..H` x `0..63`; slot label `A:11`..`H:88` = bank, page `loc/8+1`, position `loc%8+1`, as `nord-gui` `ProgLoc`) are copied into a `Plan`. Place (from any open library), swap / move, rename and clear only change the plan in memory. `Plan::changes` is the diff against the base.

## 3. Save (`save.rs`)

`save` writes a **new** `.ns4b` (never the base itself) through `rewrite_backup_file`: untouched entries are copied byte for byte, changed slots become `store_edits` puts and removes (section 5.5), and for each program placed from another library the pianos and samples the base lacks (by hash) are added. Their path is kept when it already lies under `Piano/` or `Samp Lib/`, else they go to `Piano/Imported/` or `Samp Lib/Imported/` (ASSUMED: the instrument resolves sounds by stem hash, not folder; confirm by restoring on hardware). Sounds no open library holds are counted and reported; the program is still written.

Limits: sound data being added is held in memory during the save; the writer refuses ZIP64 output (archive over 4 GB, section 5.5). Live slots and the Organ / Piano / Synth preset banks are not edited yet.

## 4. Export bundle (`bundle.rs`)

Chosen programs (any library) are written as a `.ns4pbundle`: programs at `A:11, A:12, ...` in pick order under `Program/Bank <letter>/<name>.ns4p` (` (2)` on a name clash), their sounds, and a `meta.xml` `<bundle version="1" product="46" product_version="166" content_version="0" source="-1">` with one `<file name depCnt dep<n>>` line per program, the shape of the Nord bundles in section 2.3. ASSUMED: Nord Sound Manager accepts this manifest; confirm by dragging an exported bundle into it.

## 5. Tests

`cargo test -p nord-manager`: in-memory backup and bundle fixtures (`library.rs` `fixtures`) cover listing and sound resolution, every plan operation, the save edits (sound copy, re-headed slot, valid checksum, rename / clear), a save to disk that reopens with the placed program and its sounds, and the bundle layout and manifest.

## 6. Not done

Programs of other instruments (`.ns3f`, `.np4p`, `.nw2p`, ...) are not converted; Sample Library 3 (`.nsmp3`) is not converted. Both need their formats decoded first.
