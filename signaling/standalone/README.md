# Standalone signaling

Use Node 22.13 or later with the built-in `node:sqlite` module. Run `npm ci`, then
`npm test` to build and test. Use `npm start` to serve the compiled version.
Set `REPLAYS_DIR=off` to disable the feed.

## Migrating the replay feed

Stop the old server and back up the entire replay directory before upgrading.
On first start, a storage worker imports the records in `index.json` with their
`.saito` files into `replays.sqlite` in one transaction. The existing HTTP API
and IDs stay the same. Allow space for both copies. Never run both versions
against the same directory. The old version cannot read new uploads.

Verify the list and a download before retiring the old files. **Legacy files
are preserved as a backup and are outside SQLite retention.** Move them out
of the service directory and expire them according to your backup policy.
The age and count limits apply to the active database, including imported rows.

If the old index is missing alongside recordings, malformed, or references missing
files, the feed returns HTTP 503 while signaling stays available. Stop the
service, restore the index and recordings from backup, and restart to retry.
If only the recordings survive, run `node dist/recover-index.js REPLAYS_DIR`
with the directory path. Inspect the generated `index.recovered.json`, especially
before publishing any unlisted recordings. Recovery uses modification times
for upload dates and marks scores and results unknown (0–0, unfinished).
Keep the damaged index separately and install the reviewed copy as `index.json`
before restarting. A database already migrated ignores the legacy index.
